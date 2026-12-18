//! A `call:` tool (D1359): the compiled tool action, run as a nested action of the looped call
//! with the `tool` root bound, through the executor registry, so retry, auth, hooks and the
//! pipeline apply. Its exchanges and cleanups are kept; its saves are dropped, so a value the model
//! chose never becomes a test var. An api the active profiles do not let a tool call is never
//! sent (D1375).

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use vc_model::{ActionOutcome, ApiId, Namespace, ToolCall, ToolSource};

use super::super::ActionRequest;
use super::super::call::called;
use super::tools::{ToolAt, ToolError, ToolRunner, rendered, root, unmade};
use crate::machine::ToolAsk;
use crate::{ActionReport, AiStats, CleanupSink, ExchangeNote, Frame, Render};

/// `call`: the tool's api, called with the model's arguments.
pub struct CallRunner;

#[async_trait]
impl ToolRunner for CallRunner {
    async fn run(&self, at: &mut ToolAt<'_, '_>, (ask, source): (&ToolAsk, &ToolSource)) -> Result<Value, ToolError> {
        let ToolSource::Call(tool) = source else { return Err(unmade(ask, "it is not a `call` entry")) };
        let cx = &at.request.cx;
        let api = cx.action(tool.action).and_then(|action| called(&cx.program, action)).map(|api| api.id);
        let Some(api) = api else { return Err(unmade(ask, "its action calls no api")) };
        let label = cx.program.str(api.sym()).unwrap_or("?").to_owned();
        if let Some(rule) = cx.refused_tool(api) {
            return Err(unmade(ask, &format!("the profile does not allow a tool to call `{label}` ({rule})")));
        }
        let request = nested(at.request, (ask, tool));
        let mut report = cx.executors.execute(request.clone()).await;
        kept(at, (ask, api), &mut report);
        if let ActionOutcome::Failed(failure) = &report.outcome {
            return Err(unmade(ask, &format!("its call of `{label}` failed: {}", failure.message)));
        }
        let mut render = Render::new(&request).map_err(|error| unmade(ask, &error.message))?;
        render.bind(Namespace::Response, report.response.as_deref().cloned().unwrap_or(Value::Null));
        rendered(render.value(&tool.result), ask)
    }
}

/// The request running `tool`'s action for `ask`, owned as the `looped` call is, with the `tool`
/// root bound.
fn nested(looped: &ActionRequest, (ask, tool): (&ToolAsk, &ToolCall)) -> ActionRequest {
    let frame = Frame { tool: Some(Arc::new(root(ask))), ..looped.frame.clone() };
    ActionRequest { action: tool.action, frame, ..looped.clone() }
}

/// Keeps what the tool call `ask` to `api` left: its exchanges, each noted with `api` and the last
/// with the response's `ai` numbers, its warnings, and its cleanups, handed to the frame's sink.
fn kept(at: &mut ToolAt<'_, '_>, (ask, api): (&ToolAsk, ApiId), report: &mut ActionReport) {
    let exchanges = std::mem::take(&mut report.exchanges);
    let last = exchanges.len().checked_sub(1);
    let stats = report.response.as_deref().and_then(AiStats::of);
    for (at_exchange, exchange) in exchanges.into_iter().enumerate() {
        let ai = stats.filter(|_| Some(at_exchange) == last);
        at.log.exchanged(exchange, ExchangeNote::new(Some(api), ai));
    }
    if last.is_some() {
        at.log.called.insert(ask.index, at.log.next_exchange().saturating_sub(1));
    }
    at.log.warnings.append(&mut report.warnings);
    let left = CleanupSink::keep(at.request.frame.sink.as_ref(), std::mem::take(&mut report.cleanups));
    at.log.cleanups.extend(left);
}

/// Every `call:` tool's action of `action`'s `loop`, for the start-up check (D1359).
pub fn tool_actions(action: &vc_model::Action) -> Vec<vc_model::ActionId> {
    let tools = action.agent_loop.iter().flat_map(|spec| spec.tools.values());
    tools
        .filter_map(|tool| match &tool.source {
            ToolSource::Call(call) => Some(call.action),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
#[path = "tool_call_tests.rs"]
mod tests;
