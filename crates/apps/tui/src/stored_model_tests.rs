use vc_engine::{CheckRow, ScoreRow, TestRow, TestStatus};

use super::{check, finished};

#[test]
fn a_stored_test_keeps_its_label_reason_and_time() {
    let test = TestRow {
        test_id: "users.crud#createsUser".to_owned(),
        example_row: Some(1),
        status: Some(TestStatus::Failed),
        duration_ms: 48.0,
        attempts: 2,
        message: Some("status was 500".to_owned()),
        ..TestRow::default()
    };
    let shown = finished(3, &test);
    assert_eq!((shown.label.as_str(), shown.key, shown.order, shown.attempts), ("createsUser [row 2]", 3, (0, 3), 2));
    assert_eq!(
        (shown.status, shown.duration.as_millis(), shown.reason.as_deref()),
        (TestStatus::Failed, 48, Some("status was 500"))
    );
    let blocked = TestRow { blocked_by: Some("users.crud#logsIn".to_owned()), ..TestRow::default() };
    assert_eq!(finished(0, &blocked).reason.as_deref(), Some("blocked by users.crud#logsIn"));
    assert_eq!(finished(0, &blocked).status, TestStatus::Skipped, "a test with no status stored shows as skipped");
}

#[test]
fn a_stored_check_says_what_a_failed_one_expected_and_got_and_its_score() {
    let failed = CheckRow {
        kind: "status".to_owned(),
        expected: "201".to_owned(),
        actual: Some("500".to_owned()),
        line: 9,
        ..CheckRow::default()
    };
    let shown = check(&failed);
    assert_eq!(
        (shown.label.as_str(), shown.line, shown.detail.as_deref()),
        ("status", Some(9), Some("expected 201, got 500"))
    );
    let held = CheckRow {
        passed: true,
        kind: "scores.relevance".to_owned(),
        score: Some(ScoreRow { value: Some(0.8), verdict: "pass".to_owned(), gates: false }),
        ..CheckRow::default()
    };
    let shown = check(&held);
    assert_eq!((shown.detail, shown.line, shown.score.as_deref()), (None, None, Some("0.80 measured")));
}
