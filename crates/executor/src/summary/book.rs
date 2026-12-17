//! The run's summary book (D1318): the tests with a summary and the tests their `baseline` names,
//! the instances each has heard from, and when a summary can be reduced. It is pure data that
//! the run machine holds; the reduction itself is the shell's work.

use std::collections::BTreeMap;

use vc_model::{Plan, TestId, TestStatus};

use super::job::{InstanceEnd, Sampled, SummaryJob, TestRuns};

/// Whether the instances of `test` keep samples: it has a summary, or a summary's `baseline`
/// names it.
#[must_use]
pub fn sampled(plan: &Plan, test: TestId) -> bool {
    plan.summaries.contains_key(&test) || plan.summaries.values().any(|summary| summary.baseline == Some(test))
}

/// Each sampled test's instances so far, and which summaries are still to reduce.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SummaryBook {
    tests: BTreeMap<TestId, Kept>,
}

/// One sampled test: the instances that ran, how many have ended, and its summary, if it has one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Kept {
    runs: TestRuns,
    heard: u32,
    /// The most repeats a row and cell has: the default k (D1307).
    repeat: u32,
    summary: Option<Pending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    baseline: Option<TestId>,
    allowed: bool,
    reduced: bool,
}

impl SummaryBook {
    /// The book for `plan`: every summary it runs, and the instances it plans for each test.
    #[must_use]
    pub fn new(plan: &Plan) -> Self {
        let mut tests: BTreeMap<TestId, Kept> = BTreeMap::new();
        for (&test, planned) in &plan.summaries {
            let allowed = plan.allowed_failures.contains_key(&test);
            let kept = tests.entry(test).or_default();
            kept.summary = Some(Pending { baseline: planned.baseline, allowed, reduced: false });
            kept.runs.partial = planned.partial;
            if let Some(baseline) = planned.baseline {
                tests.entry(baseline).or_default();
            }
        }
        for instance in plan.files.iter().flat_map(|file| &file.instances) {
            if let Some(kept) = tests.get_mut(&instance.test) {
                kept.runs.planned += 1;
                kept.repeat = kept.repeat.max(instance.repeat_index.saturating_add(1));
            }
        }
        Self { tests }
    }

    /// Takes in how an instance ended; returns the summaries it completes. A summary is reduced
    /// once every instance of its test has ended, and of its baseline test too.
    pub fn hear(&mut self, end: InstanceEnd) -> Vec<SummaryJob> {
        let test = end.test;
        let Some(kept) = self.tests.get_mut(&test) else { return Vec::new() };
        kept.heard += 1;
        if ran(end.status) {
            kept.runs.ran.push(Sampled::new(end.slot, end.samples));
        }
        let mut jobs = Vec::new();
        for id in self.waiting(Some(test)) {
            if self.ready(id) {
                jobs.extend(self.job(id));
            }
        }
        jobs
    }

    /// Every summary not reduced yet, as it stands: when the files are done, a test whose
    /// instances did not all run is reduced as partial (D1320).
    pub fn flush(&mut self) -> Vec<SummaryJob> {
        let mut jobs = Vec::new();
        for id in self.waiting(None) {
            jobs.extend(self.job(id));
        }
        jobs
    }

    /// The summaries not reduced yet; with `heard`, only those of that test or waiting for it.
    fn waiting(&self, heard: Option<TestId>) -> Vec<TestId> {
        let concerns =
            |id: TestId, pending: &Pending| heard.is_none_or(|heard| id == heard || pending.baseline == Some(heard));
        let summaries = self.tests.iter().filter_map(|(&id, kept)| Some((id, kept.summary?)));
        summaries.filter(|(id, pending)| !pending.reduced && concerns(*id, pending)).map(|(id, _)| id).collect()
    }

    /// Whether every instance of `test` and of its baseline test has ended.
    fn ready(&self, test: TestId) -> bool {
        let ended = |id: TestId| self.tests.get(&id).is_some_and(|kept| kept.heard >= kept.runs.planned);
        let baseline = self.tests.get(&test).and_then(|kept| kept.summary?.baseline);
        ended(test) && baseline.is_none_or(ended)
    }

    /// The job for `test`'s summary, which is then reduced.
    fn job(&mut self, test: TestId) -> Option<SummaryJob> {
        let kept = self.tests.get(&test)?;
        let pending = kept.summary?;
        let baseline = pending.baseline.and_then(|id| self.tests.get(&id)).map(|base| base.runs.clone());
        let (runs, repeat) = (kept.runs.clone(), kept.repeat.max(1));
        let job = SummaryJob { test, runs, repeat, allowed: pending.allowed, baseline };
        if let Some(pending) = self.tests.get_mut(&test).and_then(|kept| kept.summary.as_mut()) {
            pending.reduced = true;
        }
        Some(job)
    }
}

/// Whether an instance that ended with `status` ran: a blocked or skipped one is not a sample,
/// and makes its summary partial (D1303).
const fn ran(status: TestStatus) -> bool {
    !matches!(status, TestStatus::Blocked | TestStatus::Skipped)
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
