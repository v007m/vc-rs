//! The pure state machines that decide a run: [`RunOrchestrator`], [`FileOrchestrator`] and
//! [`InstanceWorkflow`], and inside a looped call, its `ConversationWorkflow` (D1349). Each is
//! `transition(state, input) -> (state, commands)` with no I/O, no clock and no async; the shells
//! in `crate::shell` (and the conversation shell in the call executor) carry out the commands and
//! feed back inputs.
//! A load run's shared lifecycle is a fixed order, so [`LoadLifecycle`] gives it as a list.

mod conversation;
mod file;
mod instance;
mod lifecycle;
mod run;

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use vc_interfaces::RunningProcess;
use vc_model::{
    ActionId, ActionOutcome, ApiId, AskedNote, CheckResult, Event, Exchange, Failure, Needs, OwnerKey, PlannedAction,
    Transcript,
};

use crate::{AiStats, ReflectedAt};

pub use conversation::{
    Called, ConversationCommand, ConversationInput, ConversationScript, ConversationWorkflow, Ending, Heard, Prompting,
    ToolAsk, ToolOutcome, TurnSeen,
};
pub use file::{FileCommand, FileEnd, FileInput, FileOrchestrator, FilePhase, Launch};
pub use instance::{
    CANCELLED, InstanceCommand, InstanceInput, InstancePhase, InstanceScript, InstanceWorkflow, Verdict,
};
pub use lifecycle::{LifecycleStep, LoadLifecycle};
pub use run::{RunCommand, RunInput, RunOrchestrator, RunPhase, RunSummary};

/// Values an action saved, by name.
pub type Saved = serde_json::Map<String, serde_json::Value>;

/// The shared lifecycle actions that failed, with their failures; instances and later shared
/// actions that need one of them are blocked with that failure (D122, D126).
pub type FailedActions = BTreeMap<ActionId, Failure>;

/// A compensating action registered by a successful call (the api's `cleanup`), or by a
/// background `command:` that is ready (D1149), run when the owning frame closes, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingCleanup {
    /// The cleanup action.
    pub action: ActionId,
    /// Its vars, rendered against the registering call's response; they stand in for its own.
    pub vars: Arc<Saved>,
    /// The background program it stops, for a background `command:`'s cleanup.
    pub stop: Option<Stopper>,
}

impl PendingCleanup {
    /// A cleanup of `action` with no vars.
    #[must_use]
    pub fn new(action: ActionId) -> Self {
        Self { action, vars: Arc::default(), stop: None }
    }

    /// The cleanup of the background `command:` `action`: it stops `process`.
    #[must_use]
    pub fn stopping(action: ActionId, process: Arc<dyn RunningProcess>) -> Self {
        Self { stop: Some(Stopper(process)), ..Self::new(action) }
    }

    /// The same cleanup with `vars`.
    #[must_use]
    pub fn with_vars(self, vars: Saved) -> Self {
        Self { vars: Arc::new(vars), ..self }
    }
}

/// A background program, held until its owner's cleanup stops it; dropped first, it is killed.
/// Two are equal when they are the same program.
#[derive(Clone)]
#[non_exhaustive]
pub struct Stopper(pub Arc<dyn RunningProcess>);

impl PartialEq for Stopper {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(Arc::as_ptr(&self.0), Arc::as_ptr(&other.0))
    }
}

impl Eq for Stopper {}

impl std::fmt::Debug for Stopper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Stopper").finish_non_exhaustive()
    }
}

/// What a worker reports when an action finishes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ActionReport {
    /// How it ended.
    pub outcome: ActionOutcome,
    /// Cleanups it registered, oldest first.
    pub cleanups: Vec<PendingCleanup>,
    /// Values it saved.
    pub saved: Saved,
    /// Vars defined as one `${fake.…}` that it generated, kept for the rest of the instance.
    pub fakes: Saved,
    /// The response of its last call, for `${<id>.…}` in later actions.
    pub response: Option<Arc<serde_json::Value>>,
    /// Its evaluated checks, in order, each reported as a `CheckEvaluated` event.
    pub checks: Vec<CheckResult>,
    /// Its calls' exchanges, whole, each reported as an `Exchanged` event before the checks;
    /// the redactor masks them, and only history and reports cut the bodies afterwards.
    pub exchanges: Vec<Exchange>,
    /// Reads of values a `script:` or `test:` action saved without declaring them in
    /// `provides`, each a V5108 warning at the action that saved the value (D186), reported as a
    /// `Warned` event.
    pub warnings: Vec<Failure>,
    /// Which of `exchanges` its failure's part sent, when only part of it failed: a loop's
    /// failing turn or a reused test's failing step. Empty when that part sent nothing; `None`
    /// means all of them.
    pub failing: Option<Range<usize>>,
    /// The failure of an earlier attempt that the action's `retry` got past: a test whose action
    /// passed only after one is flaky (D862).
    pub retried: Option<Box<Failure>>,
    /// How many times the action ran for this report: one, plus each `retry` it took (D976).
    pub attempts: u32,
    /// A looped call's notes and conversation (D1363, D1368); `None` for any other action.
    pub looped: Option<Box<LoopReport>>,
    /// What its asking pipes got (D1468), published on its first exchange.
    pub asked: Vec<AskedNote>,
    /// The URL its call was bound and sent to before any hook, when its api reflects its gRPC
    /// rpc (D1770): it names the server whose descriptors read the response (D1773). Not masked,
    /// and never shown by `Debug` (D1807); `None` for any other action.
    pub reflected_at: Option<ReflectedAt>,
}

/// What a looped call's report adds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LoopReport {
    /// One note per exchange, naming its api and its `ai` numbers (D1363). Without them every
    /// exchange is the action's api's and only the last carries the response's numbers.
    pub notes: Vec<ExchangeNote>,
    /// The conversation, reported as a `Conversed` event (D1368).
    pub transcript: Transcript,
    /// The conversations of a `repeat` or `forEach`'s earlier iterations, in order (D1385).
    pub earlier: Vec<Transcript>,
}

impl LoopReport {
    /// `notes`, one per exchange, and `transcript`.
    #[must_use]
    pub const fn new(notes: Vec<ExchangeNote>, transcript: Transcript) -> Self {
        Self { notes, transcript, earlier: Vec::new() }
    }

    /// Every conversation, the earlier iterations' first.
    pub fn transcripts(&self) -> impl Iterator<Item = &Transcript> {
        self.earlier.iter().chain(std::iter::once(&self.transcript))
    }

    /// `self` followed by the next iteration's `next`: the notes of both, in order, and every
    /// conversation, `next`'s last.
    #[must_use]
    pub fn then(mut self, next: Self) -> Self {
        self.notes.extend(next.notes);
        let before = std::mem::replace(&mut self.transcript, next.transcript);
        self.earlier.push(before);
        self.earlier.extend(next.earlier);
        self
    }
}

/// What one exchange of a looped call counts as (D1363): a model turn counts once as an `ai`
/// call of the looped api, a `call:` tool's exchange under its own api.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExchangeNote {
    /// The api it called.
    pub api: Option<ApiId>,
    /// Its `ai` numbers; `None` for an api without `ai`.
    pub ai: Option<AiStats>,
}

impl ExchangeNote {
    /// An exchange with `api`, carrying `ai`.
    #[must_use]
    pub const fn new(api: Option<ApiId>, ai: Option<AiStats>) -> Self {
        Self { api, ai }
    }
}

impl ActionReport {
    /// A passed action with no cleanups and no saved values.
    #[must_use]
    pub fn passed() -> Self {
        Self {
            outcome: ActionOutcome::Passed,
            cleanups: Vec::new(),
            saved: Saved::new(),
            fakes: Saved::new(),
            response: None,
            checks: Vec::new(),
            exchanges: Vec::new(),
            warnings: Vec::new(),
            failing: None,
            retried: None,
            attempts: 1,
            looped: None,
            asked: Vec::new(),
            reflected_at: None,
        }
    }

    /// A failed action.
    #[must_use]
    pub fn failed(failure: Failure) -> Self {
        Self { outcome: ActionOutcome::Failed(failure), ..Self::passed() }
    }

    /// The positions its failure's part's exchanges take once they follow `before` others.
    #[must_use]
    pub fn failing_after(&self, before: usize) -> Range<usize> {
        let Range { start, end } = self.failing.clone().unwrap_or(0..self.exchanges.len());
        before + start..before + end
    }
}

/// The failure of a teardown action whose worker stopped before it ended, the run not cancelled.
const TEARDOWN_CUT: &str = "the teardown action stopped before it ended";

/// The event of the teardown `action` of `owner` that was cut off while the run was not
/// cancelled: a failure, so that the run fails and the reports name its block (D279).
fn teardown_cut(action: ActionId, owner: OwnerKey) -> Event {
    let outcome = ActionOutcome::Failed(Failure::new(TEARDOWN_CUT).at(action));
    Event::ActionFinished { action, owner, outcome }
}

/// The cleanups a frame abandons, for a `CleanupsAbandoned` event: the one an abort stopped in
/// flight first, then those still on `stack`, newest first.
fn abandoned(in_flight: Option<ActionId>, stack: &[PendingCleanup]) -> Vec<ActionId> {
    in_flight.into_iter().chain(stack.iter().rev().map(|cleanup| cleanup.action)).collect()
}

/// The shared lifecycle actions of one frame (`beforeRun` or `beforeAll`) and which failed.
#[derive(Clone, Debug)]
struct SharedActions {
    owner: OwnerKey,
    failed: FailedActions,
}

impl SharedActions {
    const fn new(owner: OwnerKey) -> Self {
        Self { owner, failed: FailedActions::new() }
    }

    /// From `index`, the position and ID of the next action in `planned` to run, or `None` when
    /// they are all done. An action that needs a failed one is not run: it fails with that
    /// failure, reported in `events`.
    fn next(&mut self, planned: &[PlannedAction], index: usize, events: &mut Vec<Event>) -> (usize, Option<ActionId>) {
        let mut index = index;
        while let Some(entry) = planned.get(index) {
            let Some(failure) = self.blocking(&entry.needs) else { return (index, Some(entry.action)) };
            self.failed.insert(entry.action, failure.clone());
            let outcome = ActionOutcome::Failed(failure);
            events.push(Event::ActionFinished { action: entry.action, owner: self.owner, outcome });
            index += 1;
        }
        (index, None)
    }

    /// Notes the outcome of `entry`, the action that just ran.
    fn record(&mut self, entry: Option<&PlannedAction>, outcome: ActionOutcome) {
        if let (Some(entry), ActionOutcome::Failed(failure)) = (entry, outcome) {
            self.failed.insert(entry.action, failure);
        }
    }

    /// The failure of the first failed action among `needs`, which blocks the dependant.
    fn blocking(&self, needs: &Needs) -> Option<Failure> {
        needs.iter().find_map(|action| self.failed.get(&action)).cloned()
    }
}

#[cfg(test)]
mod abort_props;
#[cfg(test)]
mod conversation_props;
#[cfg(test)]
mod props;
#[cfg(test)]
mod sim;
#[cfg(test)]
mod summary_props;
