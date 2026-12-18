use std::time::Duration;

use crate::{
    ActionId, ActionOutcome, AskedNote, CheckResult, CleanupRecord, Exchange, Failure, FileId, OwnerKey, RunStatus,
    SummaryResult, TestResult, Totals, Transcript,
};

/// Everything observable about a run, in the order it happened (D103).
///
/// Check results and exchanges leave the executor through its redactor.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Event {
    /// The run started.
    RunStarted {
        /// Files in the plan.
        files: usize,
        /// Instances in the plan.
        instances: usize,
    },
    /// A file's `beforeAll` is about to run.
    FileStarted {
        /// The file.
        file: FileId,
    },
    /// A file's instances, `afterAll` and cleanups are done.
    FileFinished {
        /// The file.
        file: FileId,
        /// Its instances by status.
        totals: Totals,
    },
    /// An action started.
    ActionStarted {
        /// The action.
        action: ActionId,
        /// The frame it runs in.
        owner: OwnerKey,
    },
    /// An action ended, or was not run because a shared action it needs failed.
    ActionFinished {
        /// The action.
        action: ActionId,
        /// The frame it ran in.
        owner: OwnerKey,
        /// How it ended.
        outcome: ActionOutcome,
    },
    /// A call sent a request and got a response, whole; the redactor has masked it. History and
    /// reports cut its bodies at `history.maxBodySize` only after that, so a cut never splits a
    /// secret before it is masked. A polled call reports the exchange its checks judged.
    Exchanged {
        /// The call.
        action: ActionId,
        /// The frame it ran in.
        owner: OwnerKey,
        /// The request as sent and the response as received, with timings.
        exchange: Box<Exchange>,
        /// What the call's asking pipes got (D1468), on its first exchange only; masked.
        asked: Vec<AskedNote>,
    },
    /// A looped call's conversation ended (D1368): published after its exchanges and before its
    /// checks; the redactor has masked its texts, arguments and results.
    Conversed {
        /// The looped call.
        action: ActionId,
        /// The frame it ran in.
        owner: OwnerKey,
        /// Its turns and tools.
        transcript: Box<Transcript>,
    },
    /// A call's check was evaluated; the redactor has masked it.
    CheckEvaluated {
        /// The call.
        action: ActionId,
        /// The frame it ran in.
        owner: OwnerKey,
        /// The check and how it went.
        check: Box<CheckResult>,
    },
    /// An action read a value that an earlier `script:` or `test:` action saved without
    /// declaring it in `provides` (V5108, D186); the run goes on. Published before the action's
    /// `ActionFinished`; the redactor has masked it.
    Warned {
        /// The action that read the value.
        action: ActionId,
        /// The frame it ran in.
        owner: OwnerKey,
        /// The warning, at the action that saved the value.
        warning: Failure,
    },
    /// A cleanup ran.
    CleanupFinished {
        /// What ran and how it ended.
        cleanup: CleanupRecord,
    },
    /// The run was aborted (a third Ctrl-C) before these cleanups finished: the one it stopped in
    /// flight first, then those left, newest first.
    CleanupsAbandoned {
        /// The frame that registered them.
        owner: OwnerKey,
        /// The cleanup actions that did not run.
        cleanups: Vec<ActionId>,
    },
    /// A test instance ended, or a selected test was skipped.
    TestFinished {
        /// The result.
        result: TestResult,
    },
    /// A test's summary was reduced, after the test's last `TestFinished` (and its baseline
    /// test's); the redactor has masked its labels and names (D1318, D1323).
    SummaryFinished {
        /// The result.
        summary: Box<SummaryResult>,
    },
    /// The run ended.
    RunFinished {
        /// How it ended.
        status: RunStatus,
        /// Every instance by status.
        totals: Totals,
    },
    /// One second of a load run closed: what the live view shows. Its rate is over the last
    /// 3 s, its other numbers over the rolling window (the last 10 s), the users over the run
    /// so far.
    LoadTick {
        /// The second of the run that closed, from 1.
        second: u64,
        /// The virtual users running.
        users: u32,
        /// Iterations per second over the last 3 s, rounded.
        rps: u64,
        /// The median iteration latency.
        p50: Duration,
        /// The 90th percentile latency.
        p90: Duration,
        /// The 95th percentile latency.
        p95: Duration,
        /// The 99th percentile latency.
        p99: Duration,
        /// Failed iterations.
        errors: u64,
        /// The names of the thresholds failing in the rolling window, such as `p95` or
        /// `errorRate`; a test's own threshold is `<test>: <metric>`.
        breaching: Vec<String>,
        /// What the generator itself is using, for the Hosts panel (D674–D677).
        host: HostStats,
    },
}

/// What the `vc` process generating a load uses as one second closes: a slow p99 from a busy
/// generator is the generator's, not the api's. A figure the platform or transport does not
/// tell is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HostStats {
    /// The process's CPU use over the last second, in percent of one core: a generator busy
    /// on four cores reads 400.
    pub cpu_percent: Option<u32>,
    /// The process's resident memory, in bytes.
    pub memory_bytes: Option<u64>,
    /// The connections the run's transports hold open.
    pub connections: Option<u64>,
    /// The iterations so far that started more than 50 ms after their schedule, because the
    /// generator could not keep up (D674).
    pub late: u64,
}

/// An event with its run-wide sequence number, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Sequenced {
    /// The position in the run; a gap means a subscriber missed events.
    pub seq: u64,
    /// The event.
    pub event: Event,
}

/// What a subscriber receives.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Feed {
    /// The next event.
    Event(Sequenced),
    /// The subscriber's buffer was full and it missed `count` events; it should reload them from
    /// the history store.
    Missed {
        /// How many events were dropped.
        count: u64,
    },
}
