use vc_model::{RunStatus, Totals};

use super::{Gathered, RunFacts, RunSnapshot};

fn facts() -> RunFacts {
    let totals = Totals::default();
    RunFacts { id: 7, status: RunStatus::Passed, totals, started_ms: 1, duration_ms: 2, profiles: vec![], seed: None }
}

#[test]
fn a_snapshot_reads_back_as_written() {
    let snapshot = RunSnapshot::new(facts(), Gathered { files: vec!["users.crud".into()], ..Gathered::default() });
    let bytes = snapshot.to_json().unwrap();
    assert_eq!(RunSnapshot::from_json(&bytes).unwrap(), snapshot);
    assert_eq!(snapshot.run().id, 7);
}

/// A stored run's snapshot from before `skipReason` was `reason` (D865) still reads.
#[test]
fn a_snapshot_stored_with_skip_reason_still_loads() {
    let snapshot = crate::sample_snapshot(1);
    let mut stored: serde_json::Value = serde_json::from_slice(&snapshot.to_json().unwrap()).unwrap();
    let test = stored["tests"][0].as_object_mut().unwrap();
    test.remove("reason");
    test.insert("skipReason".to_owned(), serde_json::json!("parked upstream"));
    let read = RunSnapshot::from_json(&serde_json::to_vec(&stored).unwrap()).unwrap();
    assert_eq!(read.tests[0].reason.as_deref(), Some("parked upstream"));
}

#[test]
fn another_layout_or_garbage_is_refused() {
    let mut snapshot = RunSnapshot::new(facts(), Gathered::default());
    snapshot.version = 99;
    let error = RunSnapshot::from_json(&snapshot.to_json().unwrap()).unwrap_err();
    assert!(error.to_string().contains("layout 99"), "{error}");
    assert!(RunSnapshot::from_json(b"[1,2]").is_err());
}

#[test]
fn gives_every_kept_exchange_as_a_history_row() {
    let snapshot = crate::sample_snapshot(20);
    let rows = snapshot.exchanges();
    let kept: Vec<_> = snapshot.tests.iter().flat_map(|test| &test.exchanges).collect();
    assert_eq!(rows.len(), kept.len());
    assert_eq!(rows.len(), 2, "one failing test in ten keeps its exchange");
    for (row, view) in rows.iter().zip(kept) {
        assert_eq!(
            (row.api_id.as_ref(), row.status, row.url.as_str()),
            (view.api.as_ref(), Some(view.status), view.url.as_str())
        );
        assert_eq!(row.response_body, view.response_body.clone().map(String::into_bytes));
    }
}
