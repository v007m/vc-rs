//! A failed summary everywhere a run is told (D1319, D1322, D1324, D1326, D1338): the JSON
//! summary line, a `› summary` case in CTRF and `JUnit`, the HTML report's data, the history's
//! `cell` and `summary` columns and `vc history --json`, `vc run --failed` rerunning the whole
//! test, an alert's `failed` trigger, and the note `vc load` prints instead of reducing.

use std::fs;
use std::path::Path;

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::summary::moods;
use crate::{CONFIG, Project, events, of_kind, said, scores};

/// [`MOODS`](crate::summary::MOODS) gated so the angry cell fails: `passRate` 0.5 under 0.6.
fn failing() -> String {
    moods("      scores:\n        fits:\n          passRate: {$gte: 60%}\n")
}

/// A project of `tests` over [`scores::APIS`], with `config` as its config.
fn project(config: &str, tests: &str) -> Project {
    let files = [
        ("vibranium.config.yaml", config),
        ("services/assistant/assistant.api.yaml", scores::APIS),
        ("services/assistant/answers.test.yaml", tests),
    ];
    Project::new(&files)
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_json_reports_count_the_failed_summary_and_ctrf_and_junit_add_its_case() {
    let server = MockServer::start().await.unwrap();
    let project = project(CONFIG.1, &failing());
    let args = ["--reporter", "json", "--report", "ctrf,junit,html", "--out", "out"];
    let output = project.run(&server.base_url(), &args).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let all = events(&output.stdout);
    let end = of_kind(&all, "summary")[0];
    assert_eq!((&end["totals"]["summariesFailed"], &end["summaries"]["failed"]), (&1.into(), &1.into()));

    let ctrf = read_json(&project.path().join("out/ctrf.json"));
    let tests = ctrf["results"]["tests"].as_array().unwrap();
    let case = tests.iter().find(|test| test["name"].as_str().unwrap().ends_with(" › summary")).unwrap();
    assert_eq!(case["status"], "failed", "{case:#}");
    assert!(case["message"].as_str().unwrap().contains("summary.scores.fits.passRate (mood=angry)"), "{case:#}");
    assert_eq!(case["extra"]["summary"]["cells"].as_array().unwrap().len(), 2);
    assert_eq!(ctrf["results"]["extra"]["summaries"]["failed"], 1);

    let junit = fs::read_to_string(project.path().join("out/junit.xml")).unwrap();
    assert!(junit.contains("<testcase name=\"assistant.answers#answersInMood › summary\""), "{junit}");
    assert!(junit.contains("(mood=angry): expected {&quot;$gte&quot;:0.6}, got 0.5\" type=\"V5150\">"), "{junit}");
    assert!(junit.contains("name=\"summary.mood=angry.fits.passRate\" value=\"0.50"), "{junit}");

    let html = fs::read_to_string(project.path().join("out/data/summary.js")).unwrap();
    assert!(html.contains("assistant.answers#answersInMood › summary"), "{html}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_history_keeps_each_instance_s_cell_and_a_summary_row_and_lists_the_count() {
    let server = MockServer::start().await.unwrap();
    let project = project(CONFIG.1, &failing());
    project.run(&server.base_url(), &[]).assert().code(1);
    let db = rusqlite::Connection::open(project.path().join(".vibranium/history.db")).unwrap();
    let cells: Vec<Option<i64>> = db
        .prepare("SELECT cell FROM test_results WHERE summary IS NOT 1 ORDER BY cell")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(cells, [[Some(0); 8], [Some(1); 8]].concat());
    let (label, status): (String, String) = db
        .query_row("SELECT label, status FROM test_results WHERE summary = 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    assert_eq!((label.as_str(), status.as_str()), ("assistant.answers#answersInMood › summary", "failed"));
    let stored: i64 = db.query_row("SELECT summaries_failed FROM runs", [], |row| row.get(0)).unwrap();
    assert_eq!(stored, 1);
    let listed: Value = serde_json::from_slice(&project.vc(&["history", "--json"]).output().unwrap().stdout).unwrap();
    assert_eq!(listed[0]["totals"]["summariesFailed"], 1, "{listed:#}");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_reruns_the_whole_test_of_a_failed_summary() {
    let server = MockServer::start().await.unwrap();
    let project = project(CONFIG.1, &failing());
    project.run(&server.base_url(), &[]).assert().code(1);
    let again = project.run(&server.base_url(), &["--failed", "--reporter", "json"]).output().unwrap();
    assert_eq!(again.status.code(), Some(1), "{}", said(&again));
    let all = events(&again.stdout);
    assert_eq!(of_kind(&all, "testFinished").len(), 16, "every instance, though each passed: {}", said(&again));
    assert_eq!(of_kind(&all, "summaryFinished")[0]["status"], "failed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_summary_fires_the_failed_alert_and_names_its_failure() {
    let server = MockServer::start().await.unwrap();
    let (hook, mut kept, hooks) = crate::teardown::hooks().await;
    let alerts = format!("alerts:\n  - on: [failed]\n    notify:\n      - webhook: {{url: '{hook}/webhook'}}\n");
    let project = project(&format!("{}{alerts}", CONFIG.1), &failing());
    let output = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let (channel, body) = kept.recv().await.unwrap();
    hooks.abort();
    let notice: Value = serde_json::from_str(&body).unwrap();
    assert_eq!((channel.as_str(), &notice["results"]["extra"]["trigger"]), ("webhook", &"failed".into()));
    let failures = notice["results"]["extra"]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "only the summary failed: {notice:#}");
    assert_eq!(failures[0]["test"], "assistant.answers#answersInMood");
    assert!(failures[0]["message"].as_str().unwrap().contains("(mood=angry)"), "{notice:#}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_run_never_reduces_a_summary_and_says_so() {
    let server = MockServer::start().await.unwrap();
    let scenario =
        "mix:\n  - test: assistant.answers#answersInMood\n    weight: 1\nstages:\n  - {duration: 1s, users: 1}\n";
    let project = project(CONFIG.1, &failing());
    project.write("load/assistant/peak.load.yaml", scenario);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "assistant.peak", "--set", &base]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "the gate that fails a run is not judged: {shown}");
    let note = "warning: assistant.answers#answersInMood's summary is not judged in a load run";
    assert_eq!(shown.matches(note).count(), 1, "{shown}");
}
