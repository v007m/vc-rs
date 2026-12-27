//! Action executors (strategies), one per kind of action, chosen by the [`ActionExecutors`]
//! registry.

mod ai;
mod auth;
mod background;
mod cached;
mod call;
mod call_parts;
mod command;
mod converse;
mod cx;
mod descriptors;
mod encode;
#[cfg_attr(not(test), expect(dead_code, reason = "the stream driver uses it from the next PR (#92, #93)"))]
mod exchange;
mod flight;
mod format_read;
mod graphql;
mod grpc;
mod grpc_wire;
mod held;
mod hooks;
mod http_retry;
mod inline;
mod jsonrpc;
mod live;
mod looping;
mod media;
mod multipart;
mod path;
mod plugin;
mod protocol;
mod provides;
mod reflection;
mod reflection_list;
mod request;
mod retrying;
mod reuse;
mod script;
mod sink;
mod sse;
mod stream;
mod stream_call;
#[cfg(test)]
mod stream_fakes;
mod unwound;
mod websocket;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use vc_interfaces::CachedCleanup;
use vc_model::{Action, ActionId, ActionKind, Failure, OwnerKey, Program};

use crate::{ActionReport, ExecutorError, Frame, PipelineParts, Saved};

pub use auth::{
    AuthKey, ClientCerts, Lease, NoAuth, ProbedAuth, TokenCache, chosen_auth, probe_auth, probe_origin,
    steps as auth_steps,
};
pub use cached::{CacheEvent, CachedExecutor, RunCache};
pub use call::{CallExecutor, Nested, Prepared, Reply, called};
pub use command::{CommandExecutor, CommandShell};
pub use cx::ActionCx;
pub use descriptors::{Descriptors, DescriptorsAt, ReflectedAt};
pub use hooks::RuleHooks;
pub use inline::InlineExecutor;
pub use live::{LiveEnd, LiveRead, LiveStream};
pub use protocol::ProtocolRuntimes;
pub use reflection_list::reflected_descriptors;
pub use request::encode;
pub use reuse::{TestExecutor, body_actions};
pub use script::ScriptExecutor;
pub use sink::{CleanupCollector, CleanupSink};
pub use unwound::unwound;

/// How long an action may run when neither it nor the config's `defaults` sets a `timeout`.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// An action's own limit (D192): its `timeout`, else the config's `defaults.timeout`, else 30 s.
#[must_use]
pub fn own_limit(program: &Program, action: &Action) -> Duration {
    action.timeout.or(program.config.defaults.timeout).map_or(DEFAULT_TIMEOUT, vc_model::Duration::get)
}

/// The kind of an action, as the registry keys its executors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum ActionKindTag {
    /// `call:` an api.
    Call,
    /// `test:` reuse.
    Test,
    /// `script:` a hook export.
    Script,
    /// `command:` a shell command.
    Command,
    /// A request written in place (flow auth steps).
    Inline,
}

impl ActionKindTag {
    /// The tag of `kind`.
    #[must_use]
    pub const fn of(kind: &ActionKind) -> Self {
        match kind {
            ActionKind::Call(_) => Self::Call,
            ActionKind::Test(_) => Self::Test,
            ActionKind::Script(_) => Self::Script,
            ActionKind::Command(_) => Self::Command,
            ActionKind::Inline(_) => Self::Inline,
        }
    }

    /// The key it is written with.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Call => "call",
            Self::Test => "test",
            Self::Script => "script",
            Self::Command => "command",
            Self::Inline => "inline",
        }
    }
}

impl fmt::Display for ActionKindTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Runs one kind of action.
#[async_trait]
pub trait ActionExecutor: Send + Sync {
    /// Runs `request.action` and reports how it ended, with the cleanups it registered.
    async fn execute(&self, request: ActionRequest) -> ActionReport;

    /// The further actions that running `action` can run (an api's cleanup, a reused test's
    /// steps), so the start-up check reaches them.
    fn follows(&self, program: &Program, action: &Action) -> Vec<ActionId>;

    /// Opens `request.action` as a live stream (D543); only a call of a streaming api does.
    ///
    /// # Errors
    ///
    /// When the action opens no stream, or its open failed.
    async fn open_live(&self, request: ActionRequest) -> Result<LiveStream, Failure> {
        let _ = request;
        Err(Failure::new("only a call of an `sse`, `websocket` or streaming `grpc` api opens a live stream"))
    }
}

/// What an executor gets: the action, the frame it runs in, the program and the shared values.
#[derive(Clone)]
#[non_exhaustive]
pub struct ActionRequest {
    /// The action to run.
    pub action: ActionId,
    /// The frame that owns its saves and cleanups.
    pub owner: OwnerKey,
    /// The program and the executors, for nested actions.
    pub cx: Arc<ActionCx>,
    /// What it can read from the frame that runs it.
    pub frame: Frame,
}

impl ActionRequest {
    /// A run-level request for `action` alone, outside any test, with an empty frame.
    #[must_use]
    pub fn run(cx: &Arc<ActionCx>, action: ActionId) -> Self {
        Self { action, owner: OwnerKey::Run, cx: Arc::clone(cx), frame: Frame::default() }
    }

    /// A run-level request for the cleanup `action` with its given `vars`, outside any test:
    /// how a cleanup stored by the cross-run cache runs when its entry goes.
    #[must_use]
    pub fn cleanup(cx: &Arc<ActionCx>, action: ActionId, vars: &Arc<Saved>) -> Self {
        Self { action, owner: OwnerKey::Run, cx: Arc::clone(cx), frame: Frame::default().cleaning(vars) }
    }

    /// A run-level request for the cleanup the cross-run cache stored as `cleanup`: its api's
    /// `cleanup` with the stored vars; `None` when that api no longer has one.
    #[must_use]
    pub fn stored_cleanup(cx: &Arc<ActionCx>, cleanup: &CachedCleanup) -> Option<Self> {
        let program = &cx.program;
        let api = program.apis.values().find(|api| program.str(api.id.sym()) == Some(cleanup.api.as_str()))?;
        Some(Self::cleanup(cx, api.cleanup?, &Arc::new(cleanup.vars.clone())))
    }
}

impl fmt::Debug for ActionRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActionRequest")
            .field("action", &self.action)
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

/// The action executors by kind (a registry filled at start-up).
#[derive(Clone, Default)]
pub struct ActionExecutors {
    by_kind: BTreeMap<ActionKindTag, Arc<dyn ActionExecutor>>,
}

impl fmt::Debug for ActionExecutors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.by_kind.keys()).finish()
    }
}

impl ActionExecutors {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `call:` and inline requests through the request pipeline built from `parts`, and `test:`
    /// reuse, both through the cross-run cache ([`CachedExecutor`]), and `script:` through the
    /// parts' hook runner. `command:` needs a runner, so the engine adds a [`CommandExecutor`].
    #[must_use]
    pub fn standard(parts: PipelineParts) -> Self {
        let scripts = ScriptExecutor::new(parts.hook_runner.clone());
        Self::new()
            .with(ActionKindTag::Inline, Arc::new(InlineExecutor::new(parts.clone())))
            .with(ActionKindTag::Call, Arc::new(CachedExecutor::new(Arc::new(CallExecutor::new(parts)))))
            .with(ActionKindTag::Test, Arc::new(CachedExecutor::new(Arc::new(TestExecutor))))
            .with(ActionKindTag::Script, Arc::new(scripts))
    }

    /// The registry with `executor` running actions of `kind`.
    #[must_use]
    pub fn with(mut self, kind: ActionKindTag, executor: Arc<dyn ActionExecutor>) -> Self {
        self.by_kind.insert(kind, executor);
        self
    }

    /// Runs `request` with the executor for its kind, once per turn when the action has
    /// `repeat` or `forEach`, and again after a failure while its `retry` allows; an action with
    /// no executor fails.
    pub async fn execute(&self, request: ActionRequest) -> ActionReport {
        match request.cx.action(request.action).and_then(|action| action.retry) {
            Some(retry) => retrying::attempt(self, request, retry).await,
            None => self.once(request).await,
        }
    }

    /// One attempt at `request`: every turn of its loop, or the action once.
    async fn once(&self, request: ActionRequest) -> ActionReport {
        let id = request.action;
        let action = request.cx.action(id);
        let (kind, spec) =
            (action.map(|action| ActionKindTag::of(&action.kind)), action.and_then(|a| a.repeat.clone()));
        match (kind.and_then(|kind| self.by_kind.get(&kind)), spec) {
            (Some(executor), Some(spec)) => looping::iterate(Arc::clone(executor), request, &spec).await,
            (Some(executor), None) => executor.execute(request).await,
            (None, _) => ActionReport::failed(Failure::new("no executor runs this action").at(id)),
        }
    }

    /// Opens `request` as a live stream with the executor for its kind (D543).
    ///
    /// # Errors
    ///
    /// When no executor runs the action, the action opens no stream, or its open failed.
    pub async fn open_live(&self, request: ActionRequest) -> Result<LiveStream, Failure> {
        let kind = request.cx.action(request.action).map(|action| ActionKindTag::of(&action.kind));
        let executor = kind.and_then(|kind| self.by_kind.get(&kind));
        let executor = executor.ok_or_else(|| Failure::new("no executor runs this action"))?;
        executor.open_live(request).await
    }

    /// Checks that every action reachable from `roots` exists and has an executor, so a run never
    /// starts what it cannot finish.
    ///
    /// # Errors
    ///
    /// [`ExecutorError::UnknownAction`] or [`ExecutorError::NoExecutor`] for the first one found.
    pub fn check(&self, program: &Program, roots: Vec<ActionId>) -> Result<(), ExecutorError> {
        let mut todo = roots;
        let mut seen = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if !seen.insert(id) {
                continue;
            }
            let action = program.actions.get(usize::try_from(id.index()).unwrap_or(usize::MAX));
            let action = action.ok_or(ExecutorError::UnknownAction(id))?;
            let kind = ActionKindTag::of(&action.kind);
            let executor = self.by_kind.get(&kind).ok_or(ExecutorError::NoExecutor { action: id, kind })?;
            todo.extend(executor.follows(program, action));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "action_tests.rs"]
mod tests;
