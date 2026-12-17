use std::path::PathBuf;
use std::sync::Arc;

use vc_interfaces::{FindingKind, FindingRow, HistoryWriter as _, Row, RunEnd, RunFilter, RunStart, TestRow};
use vc_model::{RunStatus, TestStatus, Totals};
use vc_testkit::{FakeVcs, MemoryHistory};

use super::{ReportRequest, StoredRun, instance_label, report_choice, started, test_json};
use crate::{Engine, ReportFlags, TestTrend, sample};

/// 2026-11-05 10:22 UTC.
const STARTED: u64 = 1_793_874_120_000;

/// The sample engine over a history with a finished run 1 and a run 2 that is still going.
fn engine() -> Engine {
    let history = Arc::new(MemoryHistory::new());
    let start = RunStart {
        started_ms: STARTED,
        profiles: vec!["staging".into()],
        selector: "users.crud".into(),
        ..RunStart::default()
    };
    let first = history.begin(&start).unwrap();
    let failed = TestRow {
        test_id: "users.crud#rejectsBadEmail".into(),
        example_row: Some(1),
        status: Some(TestStatus::Failed),
        message: Some("expected 400, got 201".into()),
        ..TestRow::default()
    };
    let passed =
        TestRow { test_id: "users.crud#listsUsers".into(), status: Some(TestStatus::Passed), ..TestRow::default() };
    history.record(first, vec![Row::Test(failed), Row::Test(passed)]).unwrap();
    let totals = Totals { passed: 1, failed: 1, summaries_failed: 1, ..Totals::default() };
    let end = RunEnd { status: RunStatus::Failed, totals, finished_ms: STARTED + 1_000, snapshot: Vec::new() };
    history.finish(first, end).unwrap();
    history.begin(&RunStart { started_ms: STARTED + 60_000, ..RunStart::default() }).unwrap();
    sample::builder(FakeVcs::default()).history(history.clone(), history).build().unwrap()
}

#[test]
fn lists_the_runs_newest_first() {
    let report = engine().history(10, &RunFilter::default()).unwrap();
    let text = report.text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with("    2  2026-11-05 10:23Z  running"), "{text}");
    assert!(
        lines[1].contains("failed     1 passed · 1 failed · 1 summary failed  profile staging  users.crud"),
        "{text}"
    );
    let json = report.json();
    assert_eq!((json[1]["id"].as_u64(), json[1]["status"].as_str()), (Some(1), Some("failed")));
    assert_eq!(json[1]["totals"]["failed"], 1);
    assert_eq!(json[1]["totals"]["summariesFailed"], 1);
}

#[test]
fn hands_screens_the_stored_rows() {
    let engine = engine();
    let runs = engine.history(10, &RunFilter::default()).unwrap();
    let ids: Vec<u64> = runs.runs().iter().map(|run| run.id.get()).collect();
    assert_eq!(ids, [2, 1]);
    let shown = engine.stored("1").unwrap();
    assert_eq!((shown.run().id.get(), shown.run().status), (1, Some(RunStatus::Failed)));
    let tests: Vec<&str> = shown.tests().iter().map(|test| test.test_id.as_str()).collect();
    assert_eq!(tests, ["users.crud#rejectsBadEmail", "users.crud#listsUsers"]);
}

#[test]
fn shows_a_run_and_the_tests_that_did_not_pass() {
    let shown = engine().stored("1").unwrap();
    let text = shown.text();
    assert!(text.contains("failed   users.crud#rejectsBadEmail [row 2]\n           expected 400, got 201"), "{text}");
    assert!(!text.contains("listsUsers"), "{text}");
    assert_eq!(shown.json()["tests"][1]["status"], "passed");
    assert!(shown.json().get("findings").is_none(), "a test run has no load findings");
    assert_eq!(engine().stored("9").unwrap_err().to_string(), "history: no run 9 is stored");
    assert_eq!(engine().stored("x").unwrap_err().to_string(), "history: `x` is not a run");
}

/// A finished run whose totals have a flaky and an allowed to fail test, and its two tests.
fn flaky_allowed_engine() -> (Engine, Totals) {
    let history = Arc::new(MemoryHistory::new());
    let run = history.begin(&RunStart { started_ms: STARTED, ..RunStart::default() }).unwrap();
    let row = |id: &str, status| TestRow { test_id: id.into(), status: Some(status), ..TestRow::default() };
    let rows = vec![
        Row::Test(row("sample.t#flakes", TestStatus::Flaky)),
        Row::Test(row("sample.t#allowsFailure", TestStatus::AllowedFailure)),
    ];
    history.record(run, rows).unwrap();
    let totals = Totals { passed: 1, flaky: 1, allowed_failures: 1, ..Totals::default() };
    let end = RunEnd { status: RunStatus::Passed, totals, finished_ms: STARTED + 1_000, snapshot: Vec::new() };
    history.finish(run, end).unwrap();
    (sample::builder(FakeVcs::default()).history(history.clone(), history).build().unwrap(), totals)
}

#[test]
fn history_and_run_share_one_summary() {
    let (engine, totals) = flaky_allowed_engine();
    let listed = engine.history(10, &RunFilter::default()).unwrap().text();
    assert!(listed.contains(&format!("  {}", totals.summary())), "{listed}");
    assert_eq!(totals.summary(), "1 passed · 1 flaky · 1 allowed to fail");
    let shown = engine.stored("1").unwrap().text();
    assert!(shown.contains(&totals.summary()), "{shown}");
}

#[test]
fn history_show_says_allowed_to_fail_in_the_status_column() {
    let (engine, _) = flaky_allowed_engine();
    let shown = engine.stored("1").unwrap();
    let text = shown.text();
    assert!(text.contains("allowed to fail sample.t#allowsFailure"), "{text}");
    assert!(text.contains("flaky           sample.t#flakes"), "{text}");
    assert!(!text.contains("allowedFailure"), "{text}");
    assert_eq!(shown.json()["tests"][1]["status"], "allowedFailure", "the JSON name is unchanged");
}

#[test]
fn reports_need_a_stored_snapshot() {
    let request = ReportRequest { run: "2".into(), ..ReportRequest::default() };
    assert_eq!(engine().report(&request).unwrap_err().to_string(), "history: run 2 has no report snapshot");
}

#[test]
fn report_formats_default_to_html_and_go_in_the_run_folder() {
    let chosen = report_choice(&ReportFlags::default()).unwrap();
    assert_eq!((chosen.files, chosen.single_file), (vec!["html".to_owned()], false));
    let flags = ReportFlags { formats: vec!["ctrf, junit".into()], single_file: true, ..ReportFlags::default() };
    let chosen = report_choice(&flags).unwrap();
    assert_eq!((chosen.files.len(), chosen.single_file), (2, true));
    let flags = ReportFlags { out: Some("/tmp/r".into()), ..ReportFlags::default() };
    assert_eq!(report_choice(&flags).unwrap().flat(true).dir, PathBuf::from("/tmp/r"));
    let bad = ReportFlags { formats: vec!["spec".into()], ..ReportFlags::default() };
    assert_eq!(report_choice(&bad).unwrap_err().to_string(), "--format: `spec` is a console format");
}

#[test]
fn start_times_read_as_utc_minutes() {
    assert_eq!(started(STARTED), "2026-11-05 10:22Z");
    assert_eq!(started(0), "1970-01-01 00:00Z");
}

#[test]
fn trends_sum_up_each_test_over_the_newest_runs() {
    let history = Arc::new(MemoryHistory::new());
    let run = history.begin(&RunStart { kind: "run".into(), ..RunStart::default() }).unwrap();
    let flaky = TestRow {
        test_id: "users.crud#listsUsers".into(),
        status: Some(TestStatus::Flaky),
        duration_ms: 8.0,
        ..TestRow::default()
    };
    history.record(run, vec![Row::Test(flaky)]).unwrap();
    let engine = sample::builder(FakeVcs::default()).history(history.clone(), history).build().unwrap();
    let trend = TestTrend { test_id: "users.crud#listsUsers".into(), results: 1, failed: 0, flaky: 1, mean_ms: 8.0 };
    assert_eq!(engine.trends(10, &RunFilter::default()).unwrap(), vec![trend]);
}

#[test]
fn an_instance_label_is_the_stored_one() {
    let labelled = TestRow {
        test_id: "users.crud#listsUsers".into(),
        example_row: Some(0),
        label: Some("users.crud#listsUsers › Oslo".into()),
        ..TestRow::default()
    };
    assert_eq!(instance_label(&labelled), "users.crud#listsUsers › Oslo");
}

#[test]
fn a_stored_label_or_message_cannot_drive_the_terminal() {
    let hostile = TestRow {
        test_id: "users.crud#listsUsers".into(),
        label: Some("users.crud#listsUsers › \u{1b}]0;pwned\u{7}\u{202e}x".into()),
        status: Some(TestStatus::Failed),
        message: Some("got \u{1b}[2J".into()),
        ..TestRow::default()
    };
    assert_eq!(instance_label(&hostile), "users.crud#listsUsers › \u{fffd}]0;pwned\u{fffd}\u{fffd}x");
    let breach = FindingRow { shown: "breached p95 at \u{1b}[2J".into(), ..FindingRow::default() };
    let error = FindingRow {
        kind: FindingKind::Error,
        test_id: Some("users.crud#lists\u{202e}Users".into()),
        shown: "errors failed\n× 2".into(),
        ..FindingRow::default()
    };
    let shown =
        StoredRun { run: engine().stored("1").unwrap().run, tests: vec![hostile], findings: vec![breach, error] };
    let text = shown.text();
    assert!(!text.contains('\u{1b}') && !text.contains('\u{202e}'), "{text:?}");
    assert!(text.contains("           got \u{fffd}[2J\n"), "{text:?}");
    assert!(
        text.contains("\n  breached p95 at \u{fffd}[2J\n  test users.crud#lists\u{fffd}Users\n    errors failed"),
        "{text:?}"
    );
    assert_eq!(text.lines().filter(|line| line.contains("× 2")).count(), 1, "{text:?}");
}

#[test]
fn an_older_row_without_a_label_numbers_its_row_and_repeat_from_one() {
    let plain = TestRow { test_id: "users.crud#listsUsers".into(), ..TestRow::default() };
    assert_eq!(instance_label(&plain), "users.crud#listsUsers");
    let row = TestRow { example_row: Some(1), ..plain.clone() };
    assert_eq!(instance_label(&row), "users.crud#listsUsers [row 2]");
    let repeated = TestRow { example_row: Some(0), repeat_index: 2, ..plain };
    assert_eq!(instance_label(&repeated), "users.crud#listsUsers [row 1, repeat 3]");
}

#[test]
fn a_test_lasts_whole_milliseconds_as_the_json_reporter_writes_them() {
    let lasted = |duration_ms| test_json(&TestRow { duration_ms, ..TestRow::default() })["durationMs"].clone();
    assert_eq!(lasted(3.046_166_999_999_999_6), 3);
    assert_eq!(lasted(59.6), 59);
    assert_eq!((lasted(0.102_166), lasted(-1.0), lasted(f64::NAN)), (0.into(), 0.into(), 0.into()));
}

#[test]
fn history_prints_allowed_failure_in_words() {
    let allowed = TestRow {
        test_id: "jobs.async#failsFast".into(),
        status: Some(TestStatus::AllowedFailure),
        ..TestRow::default()
    };
    assert_eq!(test_json(&allowed)["status"], "allowedFailure");
    let shown = StoredRun { run: engine().stored("1").unwrap().run, tests: vec![allowed], findings: Vec::new() };
    assert!(shown.text().contains("  allowed to fail jobs.async#failsFast\n"), "{}", shown.text());
}
