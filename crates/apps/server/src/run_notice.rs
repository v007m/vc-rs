//! Run notices (D1600): a launcher that hands [`crate::EngineApi::run_notices`] a channel is told
//! when each `Run`, `RunLoad` and scheduled run starts and how it ended, for the desktop's
//! notifications and its count of runs in progress. A notice names the run by its selector,
//! scenario or schedule, never a value. The channel is unbounded, so no notice is ever dropped and
//! the count of runs in progress never sticks, and a send never waits, so a slow reader never
//! holds a run back; a closed channel drops the notice (D1812).

use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

/// What started a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "the desktop matches every kind (D160)")]
pub enum RunKind {
    /// A person's `Run`.
    Run,
    /// A person's `RunLoad`.
    Load,
    /// The scheduler, for one of the config's schedules (D703).
    Scheduled,
}

/// How a run ended, read from its exit code (D127).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "the desktop matches every outcome (D160)")]
pub enum RunOutcome {
    /// Exit 0.
    Passed,
    /// Exit 1: a test failed or was blocked.
    Failed,
    /// Exit 2: nothing ran.
    NothingRan,
    /// Exit 3: a load threshold was breached.
    Breached,
    /// Exit 130: the run was stopped.
    Cancelled,
    /// The run could not start, or ended with an error inside Vibranium.
    Error,
}

impl RunOutcome {
    /// The outcome exit code `exit` stands for.
    #[must_use]
    pub const fn from_exit(exit: u8) -> Self {
        match exit {
            0 => Self::Passed,
            1 => Self::Failed,
            2 => Self::NothingRan,
            3 => Self::Breached,
            130 => Self::Cancelled,
            _ => Self::Error,
        }
    }
}

/// A run started or ended. `label` is the selector's words (empty for every test), the load
/// scenario's ID or the schedule's ID.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "a run only starts and ends; the desktop matches both (D160)")]
pub enum RunNotice {
    /// The run started.
    Started { kind: RunKind, label: String },
    /// The run ended, after `duration`; `run` is its history entry, when it has one.
    Ended { kind: RunKind, label: String, outcome: RunOutcome, run: Option<u64>, duration: Duration },
}

/// Where the API's notices go: nowhere until a launcher asks for them.
#[derive(Clone, Default)]
pub struct Notices {
    sender: Option<UnboundedSender<RunNotice>>,
}

impl Notices {
    /// Notices sent to `sender`.
    pub const fn to(sender: UnboundedSender<RunNotice>) -> Self {
        Self { sender: Some(sender) }
    }

    /// Says a run of `kind` named `label` started; what says how it ended.
    pub fn started(&self, kind: RunKind, label: String) -> Running {
        self.send(RunNotice::Started { kind, label: label.clone() });
        Running { notices: self.clone(), kind, label, at: Instant::now() }
    }

    fn send(&self, notice: RunNotice) {
        if let Some(sender) = &self.sender {
            drop(sender.send(notice));
        }
    }
}

/// A run that was said to have started.
pub struct Running {
    notices: Notices,
    kind: RunKind,
    label: String,
    at: Instant,
}

impl Running {
    /// Says the run ended with `outcome`, recorded in the history as `run` when it was.
    pub fn ended(self, outcome: RunOutcome, run: Option<u64>) {
        let Self { notices, kind, label, at } = self;
        notices.send(RunNotice::Ended { kind, label, outcome, run, duration: at.elapsed() });
    }
}

/// The label of a `Run` of `selection`: its IDs, paths and tags, in that order.
pub fn selection_label(selection: Option<&vc_contracts::engine::v1::Selection>) -> String {
    selection.map_or_else(String::new, |selection| {
        let words = selection.ids.iter().chain(&selection.paths).chain(&selection.tags);
        words.map(String::as_str).collect::<Vec<_>>().join(" ")
    })
}

#[cfg(test)]
#[path = "run_notice_tests.rs"]
mod tests;
