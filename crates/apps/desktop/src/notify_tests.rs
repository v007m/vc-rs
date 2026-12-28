use std::time::Duration;

use vc_server::{RunKind, RunNotice, RunOutcome};

use super::{Counter, Message, message, took};
use crate::lifecycle::Input;
use crate::state::Place;

fn ended(kind: RunKind, label: &str, outcome: RunOutcome, millis: u64) -> RunNotice {
    RunNotice::Ended { kind, label: label.to_owned(), outcome, run: Some(7), duration: Duration::from_millis(millis) }
}

#[test]
fn a_run_that_ends_while_the_window_is_away_is_posted() {
    let notice = ended(RunKind::Run, "users.crud", RunOutcome::Failed, 4_200);
    let posted = Message { title: "Run failed".to_owned(), body: "users.crud · 4.2 s".to_owned() };
    assert_eq!(message(&notice, false), Some(posted));
}

#[test]
fn a_run_that_ends_in_front_of_the_person_is_not() {
    assert_eq!(message(&ended(RunKind::Run, "users.crud", RunOutcome::Passed, 10), true), None);
    assert_eq!(message(&ended(RunKind::Load, "checkout", RunOutcome::Breached, 10), true), None);
}

#[test]
fn a_scheduled_run_is_always_posted() {
    let posted = message(&ended(RunKind::Scheduled, "nightly", RunOutcome::Passed, 61_500), true).unwrap();
    assert_eq!(posted.title, "Scheduled run passed");
    assert_eq!(posted.body, "nightly · 1 min 1 s");
}

#[test]
fn a_start_is_never_posted() {
    let started = RunNotice::Started { kind: RunKind::Scheduled, label: "nightly".to_owned() };
    assert_eq!(message(&started, false), None);
}

#[test]
fn every_outcome_and_kind_has_its_words() {
    let cases = [
        (RunKind::Load, RunOutcome::Breached, "Load test breached a threshold"),
        (RunKind::Run, RunOutcome::NothingRan, "Run ran nothing"),
        (RunKind::Run, RunOutcome::Cancelled, "Run was cancelled"),
        (RunKind::Run, RunOutcome::Error, "Run stopped with an error"),
    ];
    for (kind, outcome, title) in cases {
        assert_eq!(message(&ended(kind, "x", outcome, 1), false).unwrap().title, title);
    }
}

#[test]
fn an_empty_label_reads_as_all_tests() {
    assert_eq!(message(&ended(RunKind::Run, "", RunOutcome::Passed, 850), false).unwrap().body, "All tests · 850 ms");
}

#[test]
fn durations_read_in_the_largest_fitting_unit() {
    assert_eq!(took(Duration::from_millis(0)), "0 ms");
    assert_eq!(took(Duration::from_millis(999)), "999 ms");
    assert_eq!(took(Duration::from_millis(1_000)), "1.0 s");
    assert_eq!(took(Duration::from_millis(59_999)), "59.9 s");
    assert_eq!(took(Duration::from_secs(192)), "3 min 12 s");
}

#[test]
fn every_notice_is_counted_for_its_server() {
    let (inputs, _received) = tokio::sync::mpsc::unbounded_channel();
    let counter = Counter { inputs, generation: 3 };
    let started = RunNotice::Started { kind: RunKind::Load, label: "checkout".to_owned() };
    assert_eq!(counter.input(&started), Input::RunStarted(3));
    assert_eq!(counter.input(&ended(RunKind::Scheduled, "nightly", RunOutcome::Error, 1)), Input::RunEnded(3));
}

#[test]
fn a_counter_says_its_server_is_bound_with_its_generation() {
    let (inputs, _received) = tokio::sync::mpsc::unbounded_channel();
    let counter = Counter { inputs, generation: 3 };
    assert_eq!(counter.bound(Place::Scratchpad), Input::Bound { project: Place::Scratchpad, generation: 3 });
}
