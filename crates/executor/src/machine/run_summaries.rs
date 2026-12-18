//! The run's summaries (D1318): each instance's end goes to the book, a complete test's summary
//! is handed to the shell to reduce, and `afterRun` waits until every one is back.

use vc_model::{SummaryStatus, TestStatus};

use super::{RunCommand, RunOrchestrator, RunPhase};
use crate::summary::{InstanceEnd, SummaryJob};

impl RunOrchestrator {
    /// An instance ended: with `--bail`, a failed or blocked one cancels the rest. Its samples go
    /// to the book; after an abort, nothing is reduced.
    pub(super) fn tested(&mut self, end: InstanceEnd, out: &mut Vec<RunCommand>) {
        if self.bail && matches!(end.status, TestStatus::Failed | TestStatus::Blocked) {
            self.cancel(out);
        }
        if !self.aborted {
            let jobs = self.book.hear(end);
            self.reduce(jobs, out);
        }
    }

    /// A summary is back. A failed one fails the run (D1153) and, with `--bail`, cancels it.
    pub(super) fn summarised(&mut self, status: SummaryStatus, out: &mut Vec<RunCommand>) {
        self.reducing = self.reducing.saturating_sub(1);
        if status == SummaryStatus::Failed {
            self.totals.summaries_failed += 1;
            if self.bail {
                self.cancel(out);
            }
        }
        if self.phase == RunPhase::Running && self.files_left == 0 && self.reducing == 0 {
            self.after_files(out);
        }
    }

    /// Every file is done: the summaries that did not complete are reduced as they stand, and
    /// `afterRun` starts once all are back. An aborted run reduces nothing and waits for none.
    pub(super) fn files_done(&mut self, out: &mut Vec<RunCommand>) {
        if !self.aborted {
            let jobs = self.book.flush();
            self.reduce(jobs, out);
        }
        if self.reducing == 0 || self.aborted {
            self.after_files(out);
        }
    }

    fn reduce(&mut self, jobs: Vec<SummaryJob>, out: &mut Vec<RunCommand>) {
        self.reducing += jobs.len();
        out.extend(jobs.into_iter().map(|job| RunCommand::Reduce(Box::new(job))));
    }
}
