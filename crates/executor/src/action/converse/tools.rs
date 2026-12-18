//! How vc answers the tools a model calls (D1357, D1358): one [`ToolRunner`] per kind of `tools`
//! entry, found by [`ToolKind`] in the [`ToolRunners`] registry. Each renders with the `tool` root
//! bound to the call. A result that does not render, or is over 256 KiB, gives the model an error
//! result and a warning: V5154 when the model left out an argument the entry reads, else V5155.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Value, json};
use vc_diagnostics::Code;
use vc_model::{Failure, LoopLimits, Namespace, ToolKind, ToolSource};
use vc_template::RenderError;

use super::answer::Log;
use super::shell::Shell;
use super::tool_call::CallRunner;
use crate::machine::{ConversationInput, ToolAsk, ToolOutcome};
use crate::{ActionRequest, Render};

/// What a tool runner works with: the looped call's render with the `tool` root bound, the
/// request running the looped call, and the conversation's log, which keeps a `call:` tool's
/// exchanges and cleanups.
pub struct ToolAt<'s, 'r> {
    /// The looped call's render.
    pub render: &'s mut Render<'r>,
    /// The request running the looped call.
    pub request: &'s ActionRequest,
    /// The conversation so far.
    pub log: &'s mut Log,
}

/// Why the model got an error result, and the warning it raised, if any.
#[derive(Debug)]
pub struct ToolError {
    /// What the model is told.
    pub why: String,
    /// The warning (V5154, V5155); `None` for an `error:` entry, which says what its author meant.
    pub warning: Option<Failure>,
}

/// Answers one kind of `tools` entry.
#[async_trait]
pub trait ToolRunner: Send + Sync {
    /// The result of the call `ask` that the entry `source` answers.
    ///
    /// # Errors
    ///
    /// The error result the model gets instead.
    async fn run(&self, at: &mut ToolAt<'_, '_>, (ask, source): (&ToolAsk, &ToolSource)) -> Result<Value, ToolError>;
}

/// The tool runners by kind (a registry).
#[derive(Clone, Default)]
pub struct ToolRunners {
    by_kind: BTreeMap<ToolKind, Arc<dyn ToolRunner>>,
}

impl ToolRunners {
    /// The runners of `result`, `results`, `call` and `error` entries.
    pub fn standard() -> Self {
        Self::default()
            .with(ToolKind::Result, Arc::new(ResultRunner))
            .with(ToolKind::Results, Arc::new(ResultsRunner))
            .with(ToolKind::Call, Arc::new(CallRunner))
            .with(ToolKind::Error, Arc::new(ErrorRunner))
    }

    /// The registry with `runner` answering entries of `kind`.
    #[must_use]
    pub fn with(mut self, kind: ToolKind, runner: Arc<dyn ToolRunner>) -> Self {
        self.by_kind.insert(kind, runner);
        self
    }

    /// The result of `ask`, answered by `source`'s runner.
    ///
    /// # Errors
    ///
    /// The error result the model gets instead.
    pub async fn run(
        &self,
        at: &mut ToolAt<'_, '_>,
        (ask, source): (&ToolAsk, &ToolSource),
    ) -> Result<Value, ToolError> {
        let kind = source.kind();
        let Some(runner) = self.by_kind.get(&kind) else {
            return Err(unmade(ask, &format!("no runner answers `{}` tools", kind.key())));
        };
        runner.run(at, (ask, source)).await
    }
}

impl Shell<'_, '_> {
    /// Runs the tool `ask` names and says what it gave.
    pub async fn run_tool(&mut self, ask: ToolAsk) -> ConversationInput {
        self.render.bind(Namespace::Tool, root(&ask));
        let source = self.looped.spec.tools.get(&ask.call.name).map(|tool| &tool.source);
        let mut at = ToolAt { render: self.render, request: self.looped.request, log: &mut self.log };
        let ran = match source {
            Some(source) => self.runners.run(&mut at, (&ask, source)).await,
            None => Err(unmade(&ask, "no entry answers it")),
        };
        let outcome = match ran {
            Ok(result) => ToolOutcome::answered(ask, result),
            Err(error) => {
                self.log.warnings.extend(error.warning);
                ToolOutcome::failed(ask, error.why)
            }
        };
        ConversationInput::ToolDone(Box::new(outcome))
    }
}

/// The `tool` root for `ask` (D1358).
pub fn root(ask: &ToolAsk) -> Value {
    let call = &ask.call;
    json!({
        "name": call.name,
        "id": call.id,
        "args": call.args,
        "turn": ask.turn,
        "index": ask.index,
        "calls": ask.calls,
    })
}

/// `result`: the same value on every call.
struct ResultRunner;

#[async_trait]
impl ToolRunner for ResultRunner {
    async fn run(&self, at: &mut ToolAt<'_, '_>, (ask, source): (&ToolAsk, &ToolSource)) -> Result<Value, ToolError> {
        let ToolSource::Result(value) = source else { return Err(unmade(ask, "it is not a `result` entry")) };
        rendered(at.render.value(value), ask)
    }
}

/// `results`: one value per call of the tool, in order; the last repeats.
struct ResultsRunner;

#[async_trait]
impl ToolRunner for ResultsRunner {
    async fn run(&self, at: &mut ToolAt<'_, '_>, (ask, source): (&ToolAsk, &ToolSource)) -> Result<Value, ToolError> {
        let ToolSource::Results(values) = source else { return Err(unmade(ask, "it is not a `results` entry")) };
        let at_call = usize::try_from(ask.calls.saturating_sub(1)).unwrap_or(usize::MAX);
        let Some(value) = values.get(at_call).or_else(|| values.last()) else { return Ok(Value::Null) };
        rendered(at.render.value(value), ask)
    }
}

/// `error`: the model gets an error result with the entry's text.
struct ErrorRunner;

#[async_trait]
impl ToolRunner for ErrorRunner {
    async fn run(&self, at: &mut ToolAt<'_, '_>, (ask, source): (&ToolAsk, &ToolSource)) -> Result<Value, ToolError> {
        let ToolSource::Error(text) = source else { return Err(unmade(ask, "it is not an `error` entry")) };
        let why = at.render.text(text).map_err(|error| not_rendered(ask, &error))?;
        Err(ToolError { why, warning: None })
    }
}

/// A rendered result, refused past 256 KiB (V5155).
pub fn rendered(value: Result<Value, RenderError>, ask: &ToolAsk) -> Result<Value, ToolError> {
    let value = value.map_err(|error| not_rendered(ask, &error))?;
    let size = value.to_string().len();
    if size > LoopLimits::RESULT_BYTES {
        return Err(unmade(ask, &format!("its result is {size} bytes; the most is {}", LoopLimits::RESULT_BYTES)));
    }
    Ok(value)
}

/// A result that did not render: the model's missing argument (V5154), or the entry's (V5155).
fn not_rendered(ask: &ToolAsk, error: &RenderError) -> ToolError {
    if error.missing && error.message.starts_with("`tool.") {
        let message = format!("the model called `{}`: {}; it got an error result", ask.call.name, error.message);
        let warning = Failure::new(message).with_code(Code::V5154.to_string());
        return ToolError { why: error.message.clone(), warning: Some(warning) };
    }
    unmade(ask, &format!("its result did not render: {}", error.message))
}

/// The tool `ask` names could not give a result: `why` (V5155).
pub fn unmade(ask: &ToolAsk, why: &str) -> ToolError {
    let message = format!("the tool `{}` gave no result: {why}; the model got an error result", ask.call.name);
    ToolError { why: why.to_owned(), warning: Some(Failure::new(message).with_code(Code::V5155.to_string())) }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
