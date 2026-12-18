//! A run's model scores in each output (D1294, D1295): the console marks an unknown score `?` and
//! a verdict read from the cache `cached`, and sums the run's judging in a `judges:` line; the
//! JSON summary, CTRF and the HTML data carry the same totals, and `JUnit` a score's model and
//! whether it was cached.

use std::fs;

use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::judge::{KEY, judging, project};
use crate::judge_budget::{config, scores};
use crate::redaction::files;
use crate::{Project, events, of_kind, said};

/// A budget of one call: of `first` and `second`, the budget refuses `second`.
fn budgeted(ai: &str) -> Project {
    project(&scores(&["first", "second"], ""), &[("vibranium.config.yaml", &config(ai))])
}

#[tokio::test(flavor = "multi_thread")]
async fn the_console_marks_unknown_and_cached_scores_and_sums_the_runs_judging() {
    let server = MockServer::start().await.unwrap();
    let project = budgeted("{budget: {calls: 1}}");
    let console = || {
        let output = project.run(&server.base_url(), &[]).env("VC_CACHE_KEY", KEY).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "an unknown never fails its call: {}", said(&output));
        said(&output)
    };
    let shown = console();
    assert!(shown.contains("  scores  first 1.00 ✓ · second unknown ?\n"), "{shown}");
    assert!(shown.contains("\njudges: 1 call · 0 cached · 1 unknown · 1 refused\n"), "{shown}");
    let again = console();
    assert!(again.contains("  scores  first 1.00 ✓ cached · second 1.00 ✓\n"), "{again}");
    assert!(again.contains("\njudges: 1 call · 1 cached\n"), "the cached verdict asks nothing: {again}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_report_carries_the_runs_judging_and_junit_each_scores_model() {
    let server = MockServer::start().await.unwrap();
    let project = budgeted("{prices: {judge-model: {input: 1000, output: 1000}}, budget: {calls: 1}}");
    let args = ["--report", "ctrf,junit,html", "--out", "out"];
    let output = judging(&project, &server, &args).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let events = events(&output.stdout);
    let judges = &of_kind(&events, "summary")[0]["judges"];
    let cost = judges["cost"].as_f64().unwrap_or_default();
    assert!(cost > 0.0, "the priced call costs: {judges}");
    let expected = json!({"calls": 1, "cached": 0, "cost": cost, "unknown": 1, "refused": 1, "budgetSpent": true});
    assert_eq!(judges, &expected);

    let ctrf: Value = serde_json::from_slice(&fs::read(project.path().join("out/ctrf.json")).unwrap()).unwrap();
    assert_eq!(ctrf["results"]["extra"]["judges"], expected);
    assert_eq!(ctrf["results"]["tests"][0]["status"], json!("passed"), "an unknown score holds");

    let junit = fs::read_to_string(project.path().join("out/junit.xml")).unwrap();
    for property in [
        r#"name="score.first.model" value="judge-model""#,
        r#"name="score.first.cached" value="false""#,
        r#"name="score.second.verdict" value="unknown""#,
    ] {
        assert!(junit.contains(property), "{property} in {junit}");
    }

    let mut written = Vec::new();
    files(&project.path().join("out/data"), &mut written);
    let html = written.iter().any(|(_, text)| text.contains(r#""judges":{"#) && text.contains(r#""budgetSpent":true"#));
    assert!(html, "the HTML data has the totals: {written:#?}");
}
