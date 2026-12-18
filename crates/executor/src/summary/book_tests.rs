use vc_model::{
    AllowFailure, FileId, Instance, InstanceId, Needs, Plan, PlannedFile, PlannedSummary, StringTable, SummaryScope,
    TestId, TestStatus,
};

use super::{SummaryBook, sampled};
use crate::summary::job::{InstanceEnd, InstanceSamples, SummaryJob};

const NONE: [SummaryJob; 0] = [];

struct Ids {
    file: FileId,
    target: TestId,
    base: TestId,
    other: TestId,
}

fn ids() -> Ids {
    let mut table = StringTable::new();
    let mut test = |name: &str| TestId::new(table.intern(name).unwrap());
    let (target, base, other) = (test("a.b#target"), test("a.b#base"), test("a.b#other"));
    Ids { file: FileId::new(table.intern("a.b").unwrap()), target, base, other }
}

fn instance(id: u32, test: TestId, row: u32, repeat: u32) -> Instance {
    Instance {
        id: InstanceId::new(id),
        test,
        example_row: Some(row),
        repeat_index: repeat,
        cell: None,
        needs: Needs::default(),
    }
}

/// `target` and `base` with two rows of two repeats each, `other` with one instance.
fn plan(ids: &Ids, summary: PlannedSummary) -> Plan {
    let mut instances = Vec::new();
    for (offset, test) in [(0, ids.target), (10, ids.base)] {
        for (at, (row, repeat)) in [(0, 0), (0, 1), (1, 0), (1, 1)].into_iter().enumerate() {
            instances.push(instance(offset + u32::try_from(at).unwrap(), test, row, repeat));
        }
    }
    instances.push(instance(20, ids.other, 0, 0));
    let file = PlannedFile { id: ids.file, before_all: vec![], instances, after_all: vec![], skipped: vec![] };
    Plan { files: vec![file], summaries: [(ids.target, summary)].into(), ..Plan::default() }
}

fn ended(plan: &Plan, id: u32, status: TestStatus) -> InstanceEnd {
    let all = plan.files.iter().flat_map(|file| &file.instances);
    let instance = all.into_iter().find(|instance| instance.id.index() == id).unwrap();
    InstanceEnd::new(instance, status, InstanceSamples::default())
}

#[test]
fn a_summary_is_reduced_once_every_instance_ended() {
    let ids = ids();
    let plan = plan(&ids, PlannedSummary::default());
    let mut book = SummaryBook::new(&plan);
    for id in 0..3 {
        assert_eq!(book.hear(ended(&plan, id, TestStatus::Passed)), NONE);
    }
    assert_eq!(book.hear(ended(&plan, 20, TestStatus::Failed)), NONE, "another test's end is not kept");
    let jobs = book.hear(ended(&plan, 3, TestStatus::Failed));
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert_eq!((job.test, job.runs.planned, job.runs.ran.len(), job.repeat), (ids.target, 4, 4, 2));
    assert!(!job.runs.scope.picks_some() && !job.allowed && job.baseline.is_none());
    assert_eq!(book.flush(), NONE, "reduced once");
}

#[test]
fn a_blocked_or_skipped_instance_is_heard_but_did_not_run() {
    let ids = ids();
    let plan = plan(&ids, PlannedSummary::default());
    let mut book = SummaryBook::new(&plan);
    let statuses = [TestStatus::Blocked, TestStatus::Skipped, TestStatus::AllowedFailure, TestStatus::Flaky];
    let jobs: Vec<_> =
        statuses.into_iter().zip(0..).flat_map(|(status, id)| book.hear(ended(&plan, id, status))).collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!((jobs[0].runs.planned, jobs[0].runs.ran.len()), (4, 2));
}

#[test]
fn a_summary_waits_for_its_baseline_test() {
    let ids = ids();
    let plan = plan(&ids, PlannedSummary { baseline: Some(ids.base), scope: SummaryScope::default() });
    assert!(sampled(&plan, ids.target) && sampled(&plan, ids.base) && !sampled(&plan, ids.other));
    let mut book = SummaryBook::new(&plan);
    for id in 0..4 {
        assert_eq!(book.hear(ended(&plan, id, TestStatus::Passed)), NONE, "the baseline is still running");
    }
    for id in 10..13 {
        assert_eq!(book.hear(ended(&plan, id, TestStatus::Passed)), NONE);
    }
    let jobs = book.hear(ended(&plan, 13, TestStatus::Passed));
    assert_eq!(jobs.len(), 1, "the baseline test has no summary of its own");
    let baseline = jobs[0].baseline.as_ref().unwrap();
    assert_eq!((baseline.planned, baseline.ran.len()), (4, 4));
}

#[test]
fn flush_reduces_what_did_not_complete_and_keeps_the_plan_s_marks() {
    let ids = ids();
    let mut plan = plan(
        &ids,
        PlannedSummary { baseline: Some(ids.base), scope: SummaryScope { picked: true, ..SummaryScope::default() } },
    );
    plan.allowed_failures
        .insert(ids.target, AllowFailure { reason: Some("flaky model".to_owned()), ..AllowFailure::default() });
    let mut book = SummaryBook::new(&plan);
    assert_eq!(book.hear(ended(&plan, 0, TestStatus::Passed)), NONE);
    let jobs = book.flush();
    assert_eq!(jobs.len(), 1);
    let job = &jobs[0];
    assert_eq!((job.runs.ran.len(), job.runs.planned), (1, 4));
    assert!(job.runs.scope.picked && job.allowed);
    assert_eq!(job.baseline.as_ref().map(|base| base.ran.len()), Some(0));
    assert_eq!(book.flush(), NONE);
    assert_eq!(book.hear(ended(&plan, 1, TestStatus::Passed)), NONE);
}

#[test]
fn a_plan_without_summaries_keeps_nothing() {
    let ids = ids();
    let mut plan = plan(&ids, PlannedSummary::default());
    plan.summaries.clear();
    let mut book = SummaryBook::new(&plan);
    assert_eq!(book, SummaryBook::default());
    assert_eq!(book.hear(ended(&plan, 0, TestStatus::Passed)), NONE);
    assert_eq!(book.flush(), NONE);
}
