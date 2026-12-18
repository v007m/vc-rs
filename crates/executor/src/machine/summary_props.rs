//! Properties of the run's summaries (D1318): a summarised test is reduced once, after its
//! instances and its baseline test's have ended and before `afterRun`; a cancel flushes what did
//! not complete; an abort reduces nothing more; a failed summary fails the run and, with
//! `--bail`, cancels it.

use std::collections::VecDeque;
use std::sync::Arc;

use proptest::prelude::*;
use vc_model::{
    Instance, InstanceId, Needs, Plan, PlannedFile, PlannedSummary, RunStatus, StringTable, SummaryScope,
    SummaryStatus, TestId, TestStatus,
};

use super::{ActionReport, FileEnd, RunCommand, RunInput, RunOrchestrator, RunSummary, sim};
use crate::summary::{InstanceEnd, InstanceSamples, SummaryJob};

/// The summarised test and its baseline test.
fn tests() -> (TestId, TestId) {
    let mut table = StringTable::new();
    let mut id = |name: &str| TestId::new(table.intern(name).unwrap());
    (id("users.crud#target"), id("users.crud#base"))
}

fn instance(id: u32, test: TestId) -> Instance {
    Instance {
        id: InstanceId::new(id),
        test,
        example_row: Some(id),
        repeat_index: 0,
        cell: None,
        needs: Needs::default(),
    }
}

/// `target` instances of the summarised test and `base` of its baseline (none when 0), in one
/// file, with one `afterRun` action.
fn plan(target: u32, base: u32) -> Arc<Plan> {
    let (summarised, baseline) = tests();
    let instances =
        (0..target).map(|id| instance(id, summarised)).chain((0..base).map(|id| instance(100 + id, baseline)));
    let file = PlannedFile { instances: instances.collect(), ..(*sim::planned_file(vec![], vec![], &[])).clone() };
    let summary = PlannedSummary { baseline: (base > 0).then_some(baseline), scope: SummaryScope::default() };
    Arc::new(Plan {
        files: vec![file],
        after_run: sim::acts(&[2]),
        summaries: [(summarised, summary)].into(),
        ..Plan::default()
    })
}

/// What the driver fed and what the machine asked, in order.
#[derive(Debug)]
enum Seen {
    Fed(RunInput),
    Did(RunCommand),
}

/// Plays the run shell: answers at once, except reductions when `defer` holds them back.
struct Driver {
    run: Option<RunOrchestrator>,
    log: Vec<Seen>,
    held: usize,
    defer: bool,
    status: SummaryStatus,
}

impl Driver {
    fn new(plan: Arc<Plan>, bail: bool, (defer, failed): (bool, bool)) -> Self {
        let status = if failed { SummaryStatus::Failed } else { SummaryStatus::Passed };
        let mut driver = Self { run: Some(RunOrchestrator::new(plan, bail)), log: Vec::new(), held: 0, defer, status };
        driver.feed(RunInput::Start);
        driver
    }

    fn feed(&mut self, input: RunInput) {
        let mut inputs = VecDeque::from([input]);
        while let Some(input) = inputs.pop_front() {
            self.log.push(Seen::Fed(input.clone()));
            let (run, commands) = self.run.take().unwrap().transition(input);
            self.run = Some(run);
            for command in commands {
                inputs.extend(self.answer(&command));
                self.log.push(Seen::Did(command));
            }
        }
    }

    fn answer(&mut self, command: &RunCommand) -> Option<RunInput> {
        match command {
            RunCommand::RunAction(_) => Some(RunInput::ActionDone(Box::new(ActionReport::passed()))),
            RunCommand::RunCleanup(_) => Some(RunInput::CleanupDone),
            RunCommand::Report(_) => Some(RunInput::Reported),
            RunCommand::Reduce(_) if self.defer => {
                self.held += 1;
                None
            }
            RunCommand::Reduce(_) => Some(RunInput::Summarised(self.status)),
            _ => None,
        }
    }

    /// Ends the instances of the plan at `order`, each with `status`.
    fn end(&mut self, plan: &Plan, order: &[usize], status: TestStatus) {
        for &at in order {
            let instance = &plan.files[0].instances[at];
            self.feed(RunInput::Tested(Box::new(InstanceEnd::new(instance, status, InstanceSamples::default()))));
        }
    }

    /// The file is done; then the held reductions come back.
    fn finish_files(&mut self) {
        self.feed(RunInput::FileDone(FileEnd::default()));
        for _ in 0..std::mem::take(&mut self.held) {
            self.feed(RunInput::Summarised(self.status));
        }
    }

    fn reduced(&self) -> Vec<(usize, &SummaryJob)> {
        let jobs = self.log.iter().enumerate();
        jobs.filter_map(
            |(at, seen)| if let Seen::Did(RunCommand::Reduce(job)) = seen { Some((at, &**job)) } else { None },
        )
        .collect()
    }

    fn position(&self, wanted: impl Fn(&Seen) -> bool) -> Option<usize> {
        self.log.iter().position(wanted)
    }

    fn finished(&self) -> Vec<RunSummary> {
        let all = self.log.iter();
        all.filter_map(|seen| if let Seen::Did(RunCommand::Finish(summary)) = seen { Some(*summary) } else { None })
            .collect()
    }
}

/// A plan's size and an order its instances end in.
fn scenario() -> impl Strategy<Value = (u32, u32, Vec<usize>)> {
    (1u32..4, 0u32..3).prop_flat_map(|(target, base)| {
        let order: Vec<usize> = (0..usize::try_from(target + base).unwrap()).collect();
        (Just(target), Just(base), Just(order).prop_shuffle())
    })
}

proptest! {
    #[test]
    fn a_summary_is_reduced_once_after_every_instance_and_before_after_run(
        (target, base, order) in scenario(), defer: bool, failed: bool, bail: bool,
    ) {
        let plan = plan(target, base);
        let mut driver = Driver::new(Arc::clone(&plan), bail, (defer, failed));
        driver.end(&plan, &order, TestStatus::Passed);
        driver.finish_files();
        let reduced = driver.reduced();
        prop_assert_eq!(reduced.len(), 1);
        let (at, job) = reduced[0];
        prop_assert_eq!((job.runs.ran.len(), job.baseline.as_ref().map(|runs| runs.ran.len())), (target as usize, (base > 0).then_some(base as usize)));
        let last_end = driver.log.iter().rposition(|seen| matches!(seen, Seen::Fed(RunInput::Tested(_))));
        let file_done = driver.position(|seen| matches!(seen, Seen::Fed(RunInput::FileDone(_))));
        prop_assert!(last_end < Some(at) && Some(at) < file_done, "reduced once the last instance ended");
        let back = driver.position(|seen| matches!(seen, Seen::Fed(RunInput::Summarised(_))));
        let after_run = driver.position(|seen| matches!(seen, Seen::Did(RunCommand::RunAction(_))));
        let report = driver.position(|seen| matches!(seen, Seen::Did(RunCommand::Report(_))));
        prop_assert!(back.is_some() && back < report);
        if bail && failed {
            prop_assert_eq!(after_run, None, "the bail cancel skips afterRun");
        } else {
            prop_assert!(back < after_run && after_run < report, "afterRun waits for the summary");
        }
        let finished = driver.finished();
        prop_assert_eq!(finished.len(), 1);
        let expected = if failed { RunStatus::Failed } else { RunStatus::Passed };
        prop_assert_eq!((finished[0].status, finished[0].totals.summaries_failed), (expected, usize::from(failed)));
        let cancelled = driver.position(|seen| matches!(seen, Seen::Did(RunCommand::Cancel))).is_some();
        prop_assert_eq!(cancelled, bail && failed, "only a failed summary under --bail cancels");
    }

    #[test]
    fn a_cancel_reduces_what_ran_as_it_stands(
        (target, base, order) in scenario(), cut in 0usize..5, skipped_report: bool, defer: bool,
    ) {
        let plan = plan(target, base);
        let cut = cut.min(order.len());
        let mut driver = Driver::new(Arc::clone(&plan), false, (defer, false));
        driver.end(&plan, &order[..cut], TestStatus::Passed);
        driver.feed(RunInput::Interrupt);
        if skipped_report {
            driver.end(&plan, &order[cut..], TestStatus::Skipped);
        }
        driver.finish_files();
        let reduced = driver.reduced();
        prop_assert_eq!(reduced.len(), 1, "a cancelled run still reduces, partial");
        let ran = order[..cut].iter().filter(|&&at| at < target as usize).count();
        prop_assert_eq!(reduced[0].1.runs.ran.len(), ran);
        let finished = driver.finished();
        prop_assert_eq!(finished.len(), 1);
        prop_assert_eq!(finished[0].status, RunStatus::Cancelled);
    }

    #[test]
    fn an_abort_reduces_nothing_more_and_still_finishes(
        (target, base, order) in scenario(), cut in 0usize..5, defer: bool,
    ) {
        let plan = plan(target, base);
        let cut = cut.min(order.len());
        let mut driver = Driver::new(Arc::clone(&plan), false, (defer, false));
        driver.end(&plan, &order[..cut], TestStatus::Passed);
        for _ in 0..3 {
            driver.feed(RunInput::Interrupt);
        }
        driver.end(&plan, &order[cut..], TestStatus::Skipped);
        driver.finish_files();
        let abort = driver.position(|seen| matches!(seen, Seen::Did(RunCommand::Abort)));
        prop_assert!(abort.is_some());
        prop_assert!(driver.reduced().iter().all(|(at, _)| Some(*at) < abort), "no reduction after the abort");
        prop_assert_eq!(driver.finished().len(), 1);
    }
}
