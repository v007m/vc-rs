use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::time;
use tokio::time::Instant;
use vc_diagnostics::Code;
use vc_model::{
    ActionId, ActionKind, ActionOutcome, Event, Feed, OwnerKey, Plan, PlannedAction, Retry, RunStatus, Template,
    TestResult, TestStatus, Totals,
};

use super::{Executor, RunOptions};
use crate::fixture::{Fixture, Server};
use crate::{
    ActionExecutors, ActionKindTag, EXIT_CANCELLED, EXIT_FAILED, EXIT_PASSED, EventBus, ExecutorError, HostLimits,
    PipelineParts, RunSummary,
};

const SECOND: Duration = Duration::from_secs(1);

pub(super) struct Outcome {
    pub(super) summary: RunSummary,
    pub(super) events: Vec<Event>,
    sent: BTreeMap<String, usize>,
    pub(super) elapsed: Duration,
}

impl Outcome {
    pub(super) fn sent(&self, path: &str) -> usize {
        self.sent.get(path).copied().unwrap_or(0)
    }

    pub(super) fn results(&self) -> Vec<&TestResult> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::TestFinished { result } => Some(result),
                _ => None,
            })
            .collect()
    }

    pub(super) fn cleaned(&self) -> Vec<ActionId> {
        self.events
            .iter()
            .filter_map(|event| match event {
                Event::CleanupFinished { cleanup } => Some(cleanup.action),
                _ => None,
            })
            .collect()
    }
}

fn executor(fixture: Fixture, options: RunOptions) -> (Executor, crate::fixture::Sent) {
    let (server, sent) = Server::new();
    let executors = ActionExecutors::standard(PipelineParts::new(server, HostLimits::spawn(64)));
    (Executor::new(fixture.cx(executors), options), sent)
}

/// Runs `plan`, interrupting at each of `interrupts` (from the start), and collects every event.
pub(super) async fn run(fixture: Fixture, plan: Plan, options: RunOptions, interrupts: &[Duration]) -> Outcome {
    let (executor, sent) = executor(fixture, options);
    let bus = EventBus::spawn();
    let mut feed = bus.subscribe(100_000);
    let start = Instant::now();
    let handle = executor.start(Arc::new(plan), bus.clone()).unwrap();
    for &at in interrupts {
        time::sleep_until(start + at).await;
        handle.interrupt();
    }
    let summary = handle.finish().await.unwrap();
    let elapsed = start.elapsed();
    bus.flush().await;
    let feeds: Vec<_> = std::iter::from_fn(|| feed.try_recv().ok()).collect();
    let mut seqs = Vec::new();
    let mut events = Vec::new();
    for feed in feeds {
        let Feed::Event(sequenced) = feed else { unreachable!("nothing is missed: {feed:?}") };
        seqs.push(sequenced.seq);
        events.push(sequenced.event);
    }
    assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>(), "run-wide numbers, in order");
    Outcome { summary, events, sent: sent.counts(), elapsed }
}

pub(super) fn totals([passed, failed, blocked, flaky, skipped]: [usize; 5]) -> Totals {
    Totals { passed, failed, blocked, flaky, skipped, allowed_failures: 0 }
}

#[tokio::test(start_paused = true)]
async fn fifty_instances_share_one_before_all_call() {
    let mut fixture = Fixture::new();
    let (setup, get) = (fixture.call("/setup"), fixture.call("/users"));
    let test = fixture.test(vec![get], None);
    let file = fixture.file;
    let plan = fixture.plan(&[setup], &[(test, 50)]);
    let outcome = run(fixture, plan, RunOptions { concurrency: 8, ..RunOptions::default() }, &[]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Passed, totals: totals([50, 0, 0, 0, 0]) });
    assert_eq!(crate::exit_code(outcome.summary), EXIT_PASSED);
    assert_eq!((outcome.sent("/setup"), outcome.sent("/users")), (1, 50));
    let started = Event::ActionStarted { action: setup, owner: OwnerKey::File(file) };
    assert_eq!(outcome.events.iter().filter(|event| **event == started).count(), 1);
    assert_eq!(outcome.events.first(), Some(&Event::RunStarted { files: 1, instances: 50 }));
    assert!(matches!(outcome.events.last(), Some(Event::RunFinished { status: RunStatus::Passed, .. })));
}

#[tokio::test(start_paused = true)]
async fn a_failed_before_all_blocks_every_instance_that_needs_it() {
    let mut fixture = Fixture::new();
    let (setup, get) = (fixture.call("/fail"), fixture.call("/users"));
    let test = fixture.test(vec![get], None);
    let plan = fixture.plan(&[setup], &[(test, 50)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Failed, totals: totals([0, 0, 50, 0, 0]) });
    assert_eq!(crate::exit_code(outcome.summary), EXIT_FAILED);
    assert_eq!((outcome.sent("/fail"), outcome.sent("/users")), (1, 0));
}

#[tokio::test(start_paused = true)]
async fn cleanups_run_newest_first_when_the_test_fails() {
    let mut fixture = Fixture::new();
    let (first, second) = (fixture.call("/users/1"), fixture.call("/users/2"));
    let steps =
        vec![fixture.creating("/create/1", first), fixture.creating("/create/2", second), fixture.call("/fail")];
    let test = fixture.test(steps, None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([0, 1, 0, 0, 0]));
    assert_eq!(outcome.cleaned(), [second, first]);
    let failure = outcome.results()[0].failure.clone().map(|failure| failure.message);
    assert_eq!(failure.as_deref(), Some("expect.status: expected [\"2xx\"], got 500"));
}

#[tokio::test(start_paused = true)]
async fn cleanups_run_when_the_run_is_cancelled() {
    let mut fixture = Fixture::new();
    let delete = fixture.call("/users/1");
    let steps = vec![fixture.creating("/create/1", delete), fixture.call("/slow"), fixture.call("/never")];
    let test = fixture.test(steps, None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[SECOND]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Cancelled, totals: totals([0, 0, 0, 0, 1]) });
    assert_eq!(crate::exit_code(outcome.summary), EXIT_CANCELLED);
    assert_eq!(outcome.cleaned(), [delete]);
    assert_eq!(outcome.sent("/never"), 0);
    assert_eq!(outcome.elapsed, 6 * SECOND, "the slow call had the 5 s grace period");
}

#[tokio::test(start_paused = true)]
async fn a_test_that_passes_on_retry_is_flaky() {
    let mut fixture = Fixture::new();
    let flaky = fixture.call("/flaky");
    let test = fixture.test(vec![flaky], Some(Retry { attempts: 2, delay: vc_model::Duration::new(SECOND) }));
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Passed, totals: totals([0, 0, 0, 1, 0]) });
    let result = outcome.results()[0];
    assert_eq!((result.status, result.attempts, outcome.sent("/flaky")), (TestStatus::Flaky, 2, 2));
    assert_eq!(outcome.elapsed, SECOND, "the retry waited its delay");
    assert_eq!(result.duration, SECOND, "its event carries the instance's time on the clock, wait included (D305)");
}

#[tokio::test(start_paused = true)]
async fn a_test_whose_step_passed_only_after_its_own_retry_is_flaky() {
    let mut fixture = Fixture::new();
    let flaky = fixture.call("/flaky");
    fixture.action_mut(flaky).retry = Some(Retry { attempts: 2, delay: vc_model::Duration::new(SECOND) });
    let test = fixture.test(vec![flaky], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Passed, totals: totals([0, 0, 0, 1, 0]) });
    let result = outcome.results()[0];
    assert_eq!((result.status, result.attempts, outcome.sent("/flaky")), (TestStatus::Flaky, 1, 2));
    assert!(result.failure.is_some(), "the failed attempt before the pass is kept");
}

#[tokio::test(start_paused = true)]
async fn a_step_that_passes_first_time_stays_passed_whatever_its_retry() {
    let mut fixture = Fixture::new();
    let users = fixture.call("/users");
    fixture.action_mut(users).retry = Some(Retry { attempts: 2, delay: vc_model::Duration::new(SECOND) });
    let test = fixture.test(vec![users], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!((outcome.results()[0].status, outcome.sent("/users")), (TestStatus::Passed, 1));
}

#[tokio::test(start_paused = true)]
async fn cleanup_false_on_a_test_action_keeps_what_the_reused_steps_made() {
    for (keep, cleaned) in [(false, 1), (true, 0)] {
        let mut fixture = Fixture::new();
        let delete = fixture.call("/users/delete");
        let create = fixture.creating("/users", delete);
        let flow = fixture.test(vec![create], None);
        let reuse = fixture.action(ActionKind::Test(flow));
        fixture.action_mut(reuse).keep = keep;
        let test = fixture.test(vec![reuse], None);
        let plan = fixture.plan(&[], &[(test, 1)]);
        let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
        assert_eq!((outcome.cleaned().len(), outcome.sent("/users/delete")), (cleaned, cleaned), "keep: {keep}");
    }
}

#[tokio::test(start_paused = true)]
async fn cancelling_during_a_retry_wait_gives_up_with_the_failure() {
    let mut fixture = Fixture::new();
    let fail = fixture.call("/fail");
    let test = fixture.test(vec![fail], Some(Retry { attempts: 3, delay: vc_model::Duration::new(10 * SECOND) }));
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[SECOND]).await;
    assert_eq!(outcome.summary, RunSummary { status: RunStatus::Cancelled, totals: totals([0, 1, 0, 0, 0]) });
    assert_eq!((outcome.sent("/fail"), outcome.elapsed), (1, SECOND));
}

#[tokio::test(start_paused = true)]
async fn a_third_interrupt_abandons_the_cleanup_it_stopped_then_the_cleanups_left() {
    let mut fixture = Fixture::new();
    let (first, second) = (fixture.call("/slow"), fixture.call("/slow"));
    let steps =
        vec![fixture.creating("/create/1", first), fixture.creating("/create/2", second), fixture.call("/slow")];
    let test = fixture.test(steps, None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[SECOND, 2 * SECOND, 3 * SECOND]).await;
    assert_eq!(outcome.summary.status, RunStatus::Cancelled);
    let abandoned = Event::CleanupsAbandoned {
        owner: OwnerKey::Instance(vc_model::InstanceId::new(0)),
        cleanups: vec![second, first],
    };
    assert!(outcome.events.contains(&abandoned), "{:?}", outcome.events);
    assert_eq!((outcome.cleaned(), outcome.elapsed), (vec![], 3 * SECOND), "the cleanup in flight was stopped");
}

#[tokio::test(start_paused = true)]
async fn bail_stops_starting_tests_after_the_first_failure() {
    let mut fixture = Fixture::new();
    let fail = fixture.call("/fail");
    let test = fixture.test(vec![fail], None);
    let plan = fixture.plan(&[], &[(test, 3)]);
    let outcome = run(fixture, plan, RunOptions { concurrency: 1, bail: true, ..RunOptions::default() }, &[]).await;
    assert_eq!((outcome.summary.status, outcome.summary.totals), (RunStatus::Failed, totals([0, 1, 0, 0, 2])));
    assert_eq!(outcome.sent("/fail"), 1, "the instances after the failure never start");
}

#[tokio::test(start_paused = true)]
async fn each_instance_runs_the_file_before_each_and_after_each() {
    let mut fixture = Fixture::new();
    let (before, after, get) = (fixture.call("/before"), fixture.call("/after"), fixture.call("/users"));
    fixture.lifecycle(|blocks| (blocks.before_each, blocks.after_each) = (vec![before], vec![after]));
    let test = fixture.test(vec![get], None);
    let plan = fixture.plan(&[], &[(test, 3)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([3, 0, 0, 0, 0]));
    assert_eq!((outcome.sent("/before"), outcome.sent("/users"), outcome.sent("/after")), (3, 3, 3));
}

#[tokio::test(start_paused = true)]
async fn run_lifecycle_actions_run_once_and_their_cleanups_run_last() {
    let mut fixture = Fixture::new();
    let delete = fixture.call("/session/end");
    let (login, report, get) = (fixture.creating("/session", delete), fixture.call("/report"), fixture.call("/users"));
    let test = fixture.test(vec![get], None);
    let mut plan = fixture.plan(&[], &[(test, 4)]);
    plan.before_run = vec![PlannedAction { action: login, needs: vc_model::Needs::default() }];
    plan.after_run = vec![report];
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([4, 0, 0, 0, 0]));
    assert_eq!((outcome.sent("/session"), outcome.sent("/report"), outcome.sent("/session/end")), (1, 1, 1));
    assert_eq!(outcome.cleaned(), [delete]);
    let started = Event::ActionStarted { action: login, owner: OwnerKey::Run };
    assert!(outcome.events.contains(&started));
}

#[tokio::test]
async fn a_plan_that_reaches_what_this_build_cannot_run_does_not_start() {
    let mut fixture = Fixture::new();
    let command = fixture.action(ActionKind::Command(Template { parts: vec![] }));
    let test = fixture.test(vec![command], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let mut unknown = plan.clone();
    let mut stranger = Fixture::new();
    stranger.test(vec![], None);
    let other = stranger.test(vec![], None);
    unknown.files[0].instances[0].test = other;
    let (executor, sent) = executor(fixture, RunOptions::default());
    let rejected = executor.start(Arc::new(plan), EventBus::spawn()).map(|_| ());
    assert_eq!(rejected, Err(ExecutorError::NoExecutor { action: command, kind: ActionKindTag::Command }));
    let missing = executor.start(Arc::new(unknown), EventBus::spawn()).map(|_| ());
    assert_eq!(missing, Err(ExecutorError::UnknownTest(other)));
    assert_eq!(sent.counts().len(), 0);
    assert!(format!("{executor:?}").contains("concurrency: 16"));
}

#[tokio::test(start_paused = true)]
async fn a_test_past_its_timeout_fails_and_each_attempt_gets_the_whole_timeout() {
    let mut fixture = Fixture::new();
    let slow = fixture.call("/slow");
    let test = fixture.test(vec![slow], Some(Retry { attempts: 1, delay: vc_model::Duration::new(SECOND) }));
    fixture.test_mut(test).timeout = Some(vc_model::Duration::new(2 * SECOND));
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([0, 1, 0, 0, 0]));
    let result = outcome.results()[0];
    let code = result.failure.as_ref().and_then(|failure| failure.code.clone());
    assert_eq!((result.attempts, code), (2, Some(Code::V5104.to_string())));
    let message = result.failure.as_ref().map(|failure| failure.message.as_str()).unwrap_or_default();
    assert!(
        message.starts_with("test timeout 2s: the test did not finish"),
        "the run output names the limit that expired: {message}"
    );
    assert_eq!((outcome.sent("/slow"), outcome.elapsed), (2, 5 * SECOND), "2 s, the 1 s delay, then 2 s");
    assert_eq!(result.duration, 5 * SECOND, "both attempts and the delay, on the executor's clock (D305)");
}

#[tokio::test(start_paused = true)]
async fn after_actions_get_their_own_limit_once_the_test_ran_past_its_timeout() {
    let mut fixture = Fixture::new();
    let (slow, after, each) = (fixture.call("/slow"), fixture.call("/after"), fixture.call("/after-each"));
    fixture.lifecycle(|blocks| blocks.after_each = vec![each]);
    let test = fixture.test(vec![slow], None);
    fixture.test_mut(test).timeout = Some(vc_model::Duration::new(2 * SECOND));
    fixture.test_mut(test).after = vec![after];
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([0, 1, 0, 0, 0]));
    let passed = |action| {
        outcome.events.iter().any(|event| {
            matches!(event, Event::ActionFinished { action: done, outcome: ActionOutcome::Passed, .. } if *done == action)
        })
    };
    assert!(passed(after) && passed(each), "the attempt's deadline has passed, yet both run: {:?}", outcome.events);
}

#[tokio::test(start_paused = true)]
async fn an_after_action_without_its_own_timeout_is_limited_only_by_its_requests() {
    let mut fixture = Fixture::new();
    let (step, after) = (fixture.call("/users"), fixture.call("/slow"));
    fixture.api_mut(after).timeout = Some(vc_model::Duration::new(90 * SECOND));
    let test = fixture.test(vec![step], None);
    fixture.test_mut(test).after = vec![after];
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([1, 0, 0, 0, 0]), "no 30 s default cuts it: {:?}", outcome.results());
    assert_eq!(outcome.elapsed, crate::fixture::SLOW);
}

/// A reuse of `[create, /slow]`, where `create` registers `delete`; and `delete`.
fn creating_then_slow(fixture: &mut Fixture) -> (ActionId, ActionId) {
    let delete = fixture.call("/users/delete");
    let steps = vec![fixture.creating("/users", delete), fixture.call("/slow")];
    let flow = fixture.test(steps, None);
    (fixture.action(ActionKind::Test(flow)), delete)
}

#[tokio::test(start_paused = true)]
async fn a_test_past_its_timeout_in_a_reuse_cleans_up_the_steps_that_finished() {
    let mut fixture = Fixture::new();
    let (reuse, delete) = creating_then_slow(&mut fixture);
    let test = fixture.test(vec![reuse], None);
    fixture.test_mut(test).timeout = Some(vc_model::Duration::new(2 * SECOND));
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    assert_eq!(outcome.summary.totals, totals([0, 1, 0, 0, 0]));
    assert_eq!((outcome.cleaned(), outcome.sent("/users/delete")), (vec![delete], 1));
}

#[tokio::test(start_paused = true)]
async fn a_reuse_cut_by_cancellation_cleans_up_the_steps_that_finished() {
    let mut fixture = Fixture::new();
    let (reuse, delete) = creating_then_slow(&mut fixture);
    let test = fixture.test(vec![reuse], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[SECOND]).await;
    assert_eq!(outcome.summary.status, RunStatus::Cancelled);
    assert_eq!((outcome.cleaned(), outcome.sent("/users/delete")), (vec![delete], 1));
}

#[tokio::test(start_paused = true)]
async fn a_reuse_past_its_own_timeout_keeps_the_cleanups_of_the_reuse_it_dropped() {
    let mut fixture = Fixture::new();
    let (inner, delete) = creating_then_slow(&mut fixture);
    let flow = fixture.test(vec![inner], None);
    let outer = fixture.action(ActionKind::Test(flow));
    fixture.action_mut(outer).timeout = Some(vc_model::Duration::new(2 * SECOND));
    let test = fixture.test(vec![outer], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    let code = outcome.results()[0].failure.as_ref().and_then(|failure| failure.code.clone());
    assert_eq!((outcome.summary.totals, code), (totals([0, 1, 0, 0, 0]), Some(Code::V5104.to_string())));
    assert_eq!((outcome.cleaned(), outcome.sent("/users/delete")), (vec![delete], 1));
}

#[tokio::test(start_paused = true)]
async fn each_check_is_reported_before_its_action_finishes() {
    let mut fixture = Fixture::new();
    let fail = fixture.call("/fail");
    let test = fixture.test(vec![fail], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    let at = |wanted: fn(&Event) -> bool| outcome.events.iter().position(wanted);
    let checked = at(|event| matches!(event, Event::CheckEvaluated { check, .. } if !check.passed));
    let finished = at(|event| matches!(event, Event::ActionFinished { .. }));
    assert!(checked.is_some() && checked < finished, "{:#?}", outcome.events);
    let code = outcome.results()[0].failure.as_ref().and_then(|failure| failure.code.clone());
    assert_eq!(code, Some(Code::V5101.to_string()));
}

#[tokio::test(start_paused = true)]
async fn reading_a_value_a_reused_test_left_undeclared_warns_and_the_run_goes_on() {
    let mut fixture = Fixture::new();
    let seed = fixture.call("/seed");
    fixture.action_mut(seed).save.values = fixture.vars(&[("token", "t")]);
    let inner = fixture.test(vec![seed], None);
    let reuse = fixture.action(ActionKind::Test(inner));
    let read = fixture.call("/users");
    fixture.api_mut(read).path = fixture.template("/users/${var.token}");
    let test = fixture.test(vec![reuse, read], None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
    let warned: Vec<_> = (outcome.events.iter())
        .filter_map(|event| match event {
            Event::Warned { action, warning, .. } => Some((*action, warning.action, warning.code.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(warned, [(read, Some(reuse), Some(Code::V5108.to_string()))]);
    assert_eq!((outcome.summary.totals, outcome.sent("/users/t")), (totals([1, 0, 0, 0, 0]), 1));
}

#[tokio::test(start_paused = true)]
async fn an_interrupter_cancels_the_run_after_finish_took_the_handle() {
    let mut fixture = Fixture::new();
    let steps = vec![fixture.call("/slow"), fixture.call("/never")];
    let test = fixture.test(steps, None);
    let plan = fixture.plan(&[], &[(test, 1)]);
    let (executor, sent) = executor(fixture, RunOptions::default());
    let handle = executor.start(Arc::new(plan), EventBus::spawn()).unwrap();
    let interrupter = handle.interrupter();
    let stop = tokio::spawn(async move {
        time::sleep(SECOND).await;
        interrupter.interrupt();
    });
    let summary = handle.finish().await.unwrap();
    stop.await.unwrap();
    assert_eq!(summary.status, RunStatus::Cancelled);
    assert_eq!(sent.counts().get("/never"), None);
}

/// A teardown action that panics reports a failure, since `Crew` catches the panic: the run
/// counts it as a failed teardown and fails, its totals as they were (D279), for `afterRun` and
/// `afterAll` alike.
#[tokio::test(start_paused = true)]
async fn a_teardown_whose_worker_panics_fails_the_run() {
    for after_all in [false, true] {
        let mut fixture = Fixture::new();
        let (crash, get) = (fixture.call("/panic"), fixture.call("/users"));
        let test = fixture.test(vec![get], None);
        let mut plan = fixture.plan(&[], &[(test, 1)]);
        if after_all {
            plan.files[0].after_all = vec![crash];
        } else {
            plan.after_run = vec![crash];
        }
        let outcome = run(fixture, plan, RunOptions::default(), &[]).await;
        assert_eq!(outcome.summary, RunSummary { status: RunStatus::Failed, totals: totals([1, 0, 0, 0, 0]) });
        assert_eq!((crate::exit_code(outcome.summary), outcome.sent("/panic")), (EXIT_FAILED, 1));
    }
}
