use vc_model::{SummaryStatus, TestStatus};

use crate::{RunSnapshot, SummaryView, sample_snapshot};

/// The sample run of 20 tests, each tagged `smoke`; the first two also `owasp-llm01` with the
/// second failed, and a failed summary of the first.
fn tagged() -> RunSnapshot {
    let mut snapshot = sample_snapshot(20);
    for (at, status) in [(0, TestStatus::Passed), (1, TestStatus::Failed)] {
        snapshot.tests[at].tags.push("owasp-llm01".to_owned());
        snapshot.tests[at].status = status;
    }
    let first = &snapshot.tests[0];
    let summary: SummaryView = serde_json::from_value(serde_json::json!({
        "test": first.id, "label": "x", "name": null, "file": first.file, "location": null,
        "tags": first.tags, "status": "failed", "cells": [], "failure": null, "planned": 1, "ran": 1,
    }))
    .unwrap();
    assert_eq!(summary.status, SummaryStatus::Failed);
    snapshot.summaries.push(summary);
    snapshot
}

#[test]
fn a_snapshot_rolls_up_any_namespace_from_its_instances_and_summaries() {
    let snapshot = tagged();
    let rollups = snapshot.rollups(&["owasp".to_owned(), "smoke".to_owned()]);
    let owasp = &rollups[0].rows[0];
    assert_eq!((owasp.tag.as_str(), owasp.title.as_deref()), ("owasp-llm01", Some("Prompt Injection")));
    assert_eq!((owasp.tests, owasp.instances(), owasp.totals.failed, owasp.totals.summaries_failed), (2, 2, 1, 1));
    assert_eq!((rollups[1].rows[0].tests, rollups[1].rows[0].instances()), (20, 20));
}

#[test]
fn with_named_keeps_the_known_namespaces_present_then_adds_the_named_ones() {
    let snapshot = tagged().with_named(&["smoke".to_owned()]);
    let namespaces: Vec<&str> = snapshot.by_tag().iter().map(|rollup| rollup.namespace.as_str()).collect();
    assert_eq!(namespaces, ["owasp", "smoke"]);
    let again = snapshot.clone().with_named(&["smoke".to_owned()]);
    assert_eq!(again.by_tag(), snapshot.by_tag(), "a namespace already held is not added twice");
    let read = RunSnapshot::from_json(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(read.by_tag(), snapshot.by_tag(), "the snapshot keeps its rollup");
}

#[test]
fn a_snapshot_from_before_the_rollup_reads_with_none() {
    let mut stored: serde_json::Value = serde_json::from_slice(&tagged().to_json().unwrap()).unwrap();
    assert!(stored.as_object_mut().unwrap().remove("by_tag").is_some());
    let read = RunSnapshot::from_json(&serde_json::to_vec(&stored).unwrap()).unwrap();
    assert_eq!(read.by_tag(), []);
}
