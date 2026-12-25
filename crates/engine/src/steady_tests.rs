use std::time::Duration;

use http::{Method, Uri};
use serde_json::{Value, json};
use vc_model::{
    ActionId, CheckKind, CheckResult, ConnectionInfo, Event, Exchange, Failure, InstanceId, Origin, OwnerKey, Path,
    Pos, RenderedRequest, Segment, SourceFileId, SourceSpan, StringTable, TestId, TestResult, TestStatus, Timing,
};

use super::{Steady, steady_exchange};

/// `event` as a fresh run's steadier shows it.
fn event(event: Event) -> Event {
    Steady::default().event(event)
}

fn exchange(uri: &'static str, timing: Timing) -> Exchange {
    let request = RenderedRequest::new(Method::GET, Uri::from_static(uri));
    let response = vc_testkit::status(200);
    Exchange { request, response, timing, connection: ConnectionInfo::default(), messages: Vec::new() }
}

fn measured(total_us: u64, dns: bool) -> Timing {
    let dns = dns.then(|| Duration::from_micros(total_us / 7));
    Timing {
        dns,
        total: Duration::from_micros(total_us),
        first_byte: Duration::from_micros(total_us / 2),
        ..Timing::default()
    }
}

fn result(strings: &mut StringTable, duration: Duration) -> TestResult {
    TestResult {
        test: TestId::new(strings.intern("users.crud#listsUsers").unwrap()),
        instance: Some(InstanceId::new(3)),
        status: TestStatus::Passed,
        attempts: 1,
        failure: None,
        reason: None,
        duration,
    }
}

#[test]
fn an_exchange_takes_the_same_stand_in_whatever_it_measured() {
    let (mut quick, mut slow) = (
        exchange("http://localhost:7491/users", measured(800, true)),
        exchange("http://localhost:7491/users", measured(93_000, true)),
    );
    steady_exchange(&mut quick);
    steady_exchange(&mut slow);
    assert_eq!(quick.timing, slow.timing);
    let total = quick.timing.total.as_millis();
    assert!((12..=71).contains(&total), "{total} ms");
    assert_eq!(quick.timing.total.subsec_micros() % 1000, 0, "whole milliseconds");
}

#[test]
fn phases_are_shares_of_the_stand_in_and_a_phase_that_did_not_happen_stays_out() {
    let mut fresh = exchange("http://localhost:7491/users/1", measured(5_000, true));
    let mut reused = exchange("http://localhost:7491/users/1", measured(5_000, false));
    steady_exchange(&mut fresh);
    steady_exchange(&mut reused);
    let total = fresh.timing.total;
    assert_eq!(fresh.timing.dns, Some(total / 10));
    assert_eq!((fresh.timing.connect, fresh.timing.tls), (None, None));
    assert_eq!(fresh.timing.first_byte, total * 85 / 100);
    assert_eq!(fresh.timing.download, total / 10);
    assert_eq!(reused.timing.dns, None);
    assert_eq!(reused.timing.total, total);
}

#[test]
fn different_calls_mostly_take_different_stand_ins() {
    let totals: std::collections::BTreeSet<_> = ["/users", "/users/1", "/users/2", "/echo", "/jobs", "/health"]
        .iter()
        .map(|path| {
            let mut sent = exchange("http://localhost:7491/", Timing::default());
            sent.request.uri = format!("http://localhost:7491{path}").parse().unwrap();
            steady_exchange(&mut sent);
            sent.timing.total
        })
        .collect();
    assert!(totals.len() >= 4, "{totals:?}");
}

#[test]
fn a_finished_test_takes_three_times_an_exchange_s_range_and_one_that_never_ran_keeps_zero() {
    let mut strings = StringTable::new();
    let ran = |measured| match event(Event::TestFinished { result: result(&mut StringTable::new(), measured) }) {
        Event::TestFinished { result } => result.duration,
        other => panic!("{other:?}"),
    };
    let (once, again) = (ran(Duration::from_micros(1_234)), ran(Duration::from_millis(900)));
    assert_eq!(once, again);
    assert!((36..=213).contains(&once.as_millis()), "{once:?}");
    assert_eq!(once.as_millis() % 3, 0);
    let skipped = event(Event::TestFinished { result: result(&mut strings, Duration::ZERO) });
    assert_eq!(skipped, Event::TestFinished { result: result(&mut strings, Duration::ZERO) });
}

#[test]
fn other_events_pass_as_they_are_and_an_exchanged_one_keeps_its_owner() {
    let started = Event::RunStarted { files: 2, instances: 9 };
    assert_eq!(event(started.clone()), started);
    let action = ActionId::new(4);
    let owner = OwnerKey::Instance(InstanceId::new(1));
    let sent = Box::new(exchange("http://localhost:7491/users", measured(4_000, false)));
    let Event::Exchanged { action: kept, owner: of, exchange, asked } =
        event(Event::Exchanged { action, owner, exchange: sent, asked: Vec::new() })
    else {
        panic!("still an exchange")
    };
    assert_eq!((kept, of, asked.len()), (action, owner, 0));
    assert!((12..=71).contains(&exchange.timing.total.as_millis()));
}

/// A `timing.<phase>` check of `action` that read `actual` ms, failed when `passed` is false.
fn timing_check(phase: &str, actual: f64, passed: bool) -> CheckResult {
    let span = SourceSpan::new(SourceFileId::new(0), Pos::new(1, 1, 0), Pos::new(1, 1, 0));
    CheckResult {
        kind: CheckKind::Timing,
        target: Some(Path { segments: vec![Segment::Key(phase.to_owned())] }),
        origin: Origin::Action(ActionId::new(4)),
        span,
        passed,
        expected: json!({"$lt": 30}),
        actual: Some(json!(actual)),
        diff: None,
        error: None,
        code: None,
        score: None,
    }
}

/// What a run's steadier shows for one call that measured `total_us` and had `checks`.
fn steadied_call(total_us: u64, checks: Vec<CheckResult>) -> Vec<Event> {
    let (action, owner) = (ActionId::new(4), OwnerKey::Instance(InstanceId::new(1)));
    let mut steady = Steady::default();
    let sent = Box::new(exchange("http://localhost:7491/jobs", measured(total_us, false)));
    let mut shown = vec![steady.event(Event::Exchanged { action, owner, exchange: sent, asked: Vec::new() })];
    shown.extend(
        checks.into_iter().map(|check| steady.event(Event::CheckEvaluated { action, owner, check: Box::new(check) })),
    );
    shown
}

fn actual(event: &Event) -> Option<Value> {
    let Event::CheckEvaluated { check, .. } = event else { return None };
    check.actual.clone()
}

#[test]
fn a_timing_check_reads_its_phase_of_its_call_s_stand_in_whatever_it_measured() {
    let checks = |ms: f64| vec![timing_check("total", ms, true), timing_check("firstByte", ms / 2.0, true)];
    let (quick, slow) = (steadied_call(131_000, checks(131.0)), steadied_call(127_000, checks(127.0)));
    assert_eq!(quick, slow);
    let Event::Exchanged { exchange, .. } = &quick[0] else { panic!("an exchange first") };
    let total_ms = exchange.timing.total.as_secs_f64() * 1000.0;
    assert_eq!(actual(&quick[1]), Some(json!(total_ms)), "the exchange's stand-in");
    assert_eq!(actual(&quick[2]), Some(json!((exchange.timing.total * 850 / 1000).as_secs_f64() * 1000.0)));
    let unsteadied = vec![timing_check("dns", 0.0, true), timing_check("firstToken", 9.5, true)];
    let kept: Vec<_> = steadied_call(5_000, unsteadied).iter().skip(1).map(actual).collect();
    assert_eq!(kept, [Some(json!(0.0)), Some(json!(9.5))], "a phase that did not happen, and one with no stand-in");
}

#[test]
fn a_failed_timing_check_s_test_says_the_steady_reading() {
    let finished = |ms: f64| {
        let (action, owner) = (ActionId::new(4), OwnerKey::Instance(InstanceId::new(1)));
        let mut steady = Steady::default();
        let sent = Box::new(exchange("http://localhost:7491/jobs", measured(5_000, false)));
        drop(steady.event(Event::Exchanged { action, owner, exchange: sent, asked: Vec::new() }));
        let check = Box::new(timing_check("total", ms, false));
        drop(steady.event(Event::CheckEvaluated { action, owner, check }));
        let message = format!("expect.timing.total: expected {{\"$lt\":30}}, got {ms:.2}ms");
        let failure = Some(Failure::new(message).at(action));
        let failed = TestResult {
            status: TestStatus::Failed,
            failure,
            ..result(&mut StringTable::new(), Duration::from_millis(9))
        };
        match steady.event(Event::TestFinished { result: failed }) {
            Event::TestFinished { result } => result.failure.map(|failure| failure.message),
            other => panic!("{other:?}"),
        }
    };
    let (first, second) = (finished(131.0), finished(127.0));
    assert_eq!(first, second);
    assert!(first.as_deref().is_some_and(|message| !message.contains("131.00ms")), "{first:?}");
}
