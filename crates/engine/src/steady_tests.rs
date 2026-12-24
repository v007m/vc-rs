use std::time::Duration;

use http::{Method, Uri};
use vc_model::{
    ActionId, ConnectionInfo, Event, Exchange, InstanceId, OwnerKey, RenderedRequest, StringTable, TestId, TestResult,
    TestStatus, Timing,
};

use super::{event, steady_exchange};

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
