//! How a run ends: an abort that halts it, the cleanups it abandons, and its final status.

use vc_model::{ActionId, Event, OwnerKey, RunStatus, SkippedTest, TestResult, TestStatus};

use super::{RunCommand, RunOrchestrator, RunPhase, RunSummary};

impl RunOrchestrator {
    /// The cleanup in flight ended, `stopped` by an abort or not. After an abort, the cleanups
    /// left are abandoned, the stopped one first.
    pub(super) fn cleaned(&mut self, stopped: bool, out: &mut Vec<RunCommand>) {
        if stopped {
            self.abort(out);
        }
        let in_flight = self.cleaning.take().filter(|_| stopped);
        if self.aborted { self.halt(in_flight, out) } else { self.next_cleanup(out) }
    }

    /// Stops now. A cleanup in flight reports first, so that it is abandoned only if the abort
    /// stopped it; [`Self::cleaned`] then abandons the rest.
    pub(super) fn abort(&mut self, out: &mut Vec<RunCommand>) {
        if self.aborted {
            return;
        }
        self.cancelled = true;
        self.aborted = true;
        out.push(RunCommand::Abort);
        if self.cleaning.is_none() {
            self.halt(None, out);
        }
    }

    /// Abandons the run's cleanups, `in_flight` first, then finishes once the files have stopped.
    fn halt(&mut self, in_flight: Option<ActionId>, out: &mut Vec<RunCommand>) {
        let cleanups = crate::machine::abandoned(in_flight, &self.cleanups);
        self.cleanups.clear();
        if !cleanups.is_empty() {
            out.push(RunCommand::Emit(Event::CleanupsAbandoned { owner: OwnerKey::Run, cleanups }));
        }
        match self.phase {
            RunPhase::Running if self.files_left > 0 => {}
            RunPhase::Reporting => self.finish(out),
            _ => self.finish_now(out),
        }
    }

    /// Finishes without `afterRun`, cleanups or waiting for the subscribers.
    pub(super) fn finish_now(&mut self, out: &mut Vec<RunCommand>) {
        let summary = self.summary();
        out.push(RunCommand::Emit(Event::RunFinished { status: summary.status, totals: summary.totals }));
        self.finish(out);
    }

    pub(super) fn finish(&mut self, out: &mut Vec<RunCommand>) {
        let summary = self.summary();
        self.phase = RunPhase::Finished(summary.status);
        out.push(RunCommand::Finish(summary));
    }

    pub(super) const fn summary(&self) -> RunSummary {
        let status = if self.interrupts > 0 {
            RunStatus::Cancelled
        } else if self.totals.failures() > 0 || self.teardown_failures > 0 || self.setup_failures > 0 {
            RunStatus::Failed
        } else {
            RunStatus::Passed
        };
        RunSummary { status, totals: self.totals }
    }
}

/// The result reported for a test the plan skips, with its reason.
pub(in crate::machine) fn skipped(test: &SkippedTest) -> TestResult {
    TestResult {
        test: test.test,
        instance: None,
        status: TestStatus::Skipped,
        attempts: 0,
        failure: None,
        reason: Some(test.reason.clone()),
        duration: std::time::Duration::ZERO,
    }
}
