use std::sync::Arc;

use serde_json::{Value, json};
use vc_adapter_reporters::sample_snapshot;
use vc_interfaces::{HistoryWriter as _, RunEnd, RunStart};
use vc_model::{RunStatus, Stopped, SummaryStatus, Totals};
use vc_testkit::{FakeVcs, MemoryHistory};

use crate::{Engine, sample};

/// A conversation that asked `opening` and stopped as `answered`.
fn transcript(opening: &str) -> Value {
    json!({"stopped": "answered", "elapsedMs": 12, "opening": opening, "turns": [], "usage": {}, "cost": null, "user": null})
}

/// The sample snapshot of two tests, with a failed summary of the first and three conversations:
/// the second test's, a file's `beforeAll` and the run's.
fn snapshot() -> Vec<u8> {
    let mut whole: Value = serde_json::from_slice(&sample_snapshot(2).to_json().unwrap()).unwrap();
    whole["summaries"] = json!([{
        "test": "service0.area#checksThing0", "label": "service0.area#checksThing0 › summary", "name": null,
        "file": "service0.area", "location": null, "tags": [], "status": "failed", "cells": [],
        "failure": {"message": "passRate 50% is not ≥ 90%", "code": "V5150", "action": null},
        "planned": 4, "ran": 2,
    }]);
    whole["conversations"] = json!([
        {"action": "chat", "owner": {"kind": "instance", "instance": 1}, "transcript": transcript("where is 4411")},
        {"action": "seed", "owner": {"kind": "file", "file": "service0.area"}, "transcript": transcript("seed")},
        {"action": "warm", "owner": {"kind": "run"}, "transcript": transcript("warm")},
    ]);
    serde_json::to_vec(&whole).unwrap()
}

/// An engine over a history with run 1, stored with `snapshot`.
fn engine(snapshot: Vec<u8>) -> Engine {
    let history = Arc::new(MemoryHistory::new());
    let run = history.begin(&RunStart { started_ms: 1, ..RunStart::default() }).unwrap();
    let end = RunEnd { status: RunStatus::Failed, totals: Totals::default(), finished_ms: 2, snapshot };
    history.finish(run, end).unwrap();
    sample::builder(FakeVcs::default()).history(history.clone(), history).build().unwrap()
}

#[test]
fn a_stored_run_gives_back_the_summaries_and_conversations_its_snapshot_keeps() {
    let stored = engine(snapshot()).stored("1").unwrap();
    let [summary] = stored.summaries() else { panic!("{:?}", stored.summaries()) };
    assert_eq!((summary.test.as_str(), summary.status), ("service0.area#checksThing0", SummaryStatus::Failed));
    assert_eq!((summary.planned, summary.ran), (4, 2));
    let failure = summary.failure.as_ref().map(|failure| (failure.code.as_deref(), failure.message.as_str()));
    assert_eq!(failure, Some((Some("V5150"), "passRate 50% is not ≥ 90%")));
    let owners: Vec<(&str, &str)> =
        stored.conversations().iter().map(|talk| (talk.action.as_str(), talk.owner.as_str())).collect();
    assert_eq!(owners, [("chat", "Checks thing 1"), ("seed", "service0.area"), ("warm", "run")]);
    let [chat, ..] = stored.conversations() else { panic!() };
    assert_eq!(
        (chat.transcript.stopped, chat.transcript.opening.as_deref()),
        (Stopped::Answered, Some("where is 4411"))
    );
}

#[test]
fn a_run_without_a_readable_snapshot_still_shows_with_no_summaries_or_conversations() {
    for kept in [Vec::new(), b"{\"version\": 9}".to_vec()] {
        let stored = engine(kept).stored("1").unwrap();
        assert_eq!((stored.summaries(), stored.conversations()), (&[][..], &[][..]));
        assert_eq!(stored.run().id.get(), 1);
    }
}
