use super::{ActionOutcome, Failure, TestResult, TestStatus, Totals};
use crate::ActionId;

#[test]
fn failures_carry_code_and_action() {
    let failure = Failure::new("boom").with_code("V5105").at(ActionId::new(2));
    assert_eq!(failure.code.as_deref(), Some("V5105"));
    assert_eq!(failure.action, Some(ActionId::new(2)));
    assert_eq!(failure.message, "boom");
    assert_eq!(ActionOutcome::Failed(failure.clone()).failure(), Some(&failure));
    assert_eq!(ActionOutcome::Passed.failure(), None);
}

/// A result stored before `skip_reason` was `reason` (D865) still reads.
#[test]
fn a_result_stored_with_skip_reason_still_reads() {
    let stored = serde_json::json!({
        "test": 1, "instance": null, "status": "Skipped", "attempts": 0, "failure": null,
        "skip_reason": "parked", "duration": {"secs": 0, "nanos": 0}
    });
    let result: TestResult = serde_json::from_value(stored).unwrap();
    assert_eq!(result.reason.as_deref(), Some("parked"));
}

#[test]
fn totals_summary_leaves_out_zeros_after_passed() {
    let totals = Totals { passed: 0, blocked: 1, skipped: 1, allowed_failures: 1, ..Totals::default() };
    assert_eq!(totals.summary(), "0 passed · 1 blocked · 1 skipped · 1 allowed to fail");
    let totals = Totals { passed: 1, flaky: 1, allowed_failures: 1, ..Totals::default() };
    assert_eq!(totals.summary(), "1 passed · 1 flaky · 1 allowed to fail");
    assert_eq!(Totals::default().summary(), "0 passed");
}

#[test]
fn a_status_has_one_word_and_serde_names_do_not_change() {
    assert_eq!(TestStatus::AllowedFailure.word(), "allowed to fail");
    assert_eq!(TestStatus::AllowedFailure.to_string(), "allowedFailure");
    assert_eq!([TestStatus::Passed.word(), TestStatus::Blocked.word()], ["passed", "blocked"]);
}

#[test]
fn totals_count_each_status_in_its_own_field() {
    let mut totals = Totals::default();
    let statuses = [
        TestStatus::Passed,
        TestStatus::Failed,
        TestStatus::Blocked,
        TestStatus::Flaky,
        TestStatus::Skipped,
        TestStatus::AllowedFailure,
    ];
    for (n, status) in statuses.into_iter().enumerate() {
        for _ in 0..=n {
            totals.add(status);
        }
    }
    let counted =
        Totals { passed: 1, failed: 2, blocked: 3, flaky: 4, skipped: 5, allowed_failures: 6, summaries_failed: 0 };
    assert_eq!(totals, counted);
    assert_eq!((totals.total(), totals.failures()), (21, 5), "an allowed failure does not fail the run (D248)");
}

#[test]
fn merged_totals_add_field_by_field() {
    let totals = |n: usize| Totals {
        passed: n,
        failed: 2 * n,
        blocked: 3 * n,
        flaky: 4 * n,
        skipped: 5 * n,
        allowed_failures: 6 * n,
        summaries_failed: 7 * n,
    };
    let mut merged = totals(1);
    merged.merge(totals(10));
    assert_eq!(merged, totals(11));
}

#[test]
fn a_failed_summary_fails_the_run_but_counts_no_instance() {
    let totals = Totals { passed: 3, failed: 1, summaries_failed: 1, ..Totals::default() };
    assert_eq!((totals.total(), totals.failures()), (4, 2), "D1319");
    assert_eq!(totals.summary(), "3 passed · 1 failed · 1 summary failed");
    let two = Totals { passed: 3, summaries_failed: 2, ..Totals::default() };
    assert_eq!(two.summary(), "3 passed · 2 summaries failed");
}

#[test]
fn a_status_reads_as_one_word_everywhere() {
    use super::RunStatus;
    let tests = [
        TestStatus::Passed,
        TestStatus::Failed,
        TestStatus::Blocked,
        TestStatus::Flaky,
        TestStatus::Skipped,
        TestStatus::AllowedFailure,
    ];
    assert_eq!(
        tests.map(|status| status.to_string()),
        ["passed", "failed", "blocked", "flaky", "skipped", "allowedFailure"]
    );
    let runs = [RunStatus::Passed, RunStatus::Failed, RunStatus::Cancelled];
    assert_eq!(runs.map(|status| status.to_string()), ["passed", "failed", "cancelled"]);
}
