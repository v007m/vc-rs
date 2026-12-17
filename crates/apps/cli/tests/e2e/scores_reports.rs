//! A run's scores in each output (D1208): the console's `scores` line and V5145 reason, the
//! JSON events, the CTRF, `JUnit` and HTML reports, and the history's columns.

use std::fs;

use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::redaction::files;
use crate::scores::APIS;
use crate::{CONFIG, Project, events, of_kind, said};

/// One gating score the echo misses and one measured score it meets.
const SCORED: &str = "\
tests:
  - id: namesTheCapital
    call: assistant#ask
    vars: {question: The capital of France is Paris.}
    expect:
      scores:
        namesRome: {scorer: match, mode: contains, value: Rome, threshold: 1}
        namesParis: {scorer: match, mode: contains, value: Paris, weight: 0}
";

const REASON: &str = r#"the answer does not match "Rome" (`mode: contains`)"#;

fn project() -> Project {
    Project::new(&[
        CONFIG,
        ("services/assistant/assistant.api.yaml", APIS),
        ("services/assistant/answers.test.yaml", SCORED),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn the_console_shows_a_scores_line_and_the_reason_a_gate_missed() {
    let server = MockServer::start().await.unwrap();
    let output = project().run(&server.base_url(), &[]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("  scores  namesRome 0.00 ✕ · namesParis 1.00 (measured)\n"), "{shown}");
    assert!(shown.contains(&format!(r#"expected {{"$gte":1}}, got 0 ({REASON})"#)), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_report_and_the_history_carry_each_score() {
    let server = MockServer::start().await.unwrap();
    let project = project();
    let mut run =
        project.run(&server.base_url(), &["--report", "ctrf,junit,html", "--out", "out", "--reporter", "json"]);
    let output = run.output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    in_events(&output.stdout);
    in_reports(&project);
    assert_eq!(
        stored(&project),
        [
            ("namesRome".to_owned(), Some(0.0), "fail".to_owned(), true),
            ("namesParis".to_owned(), Some(1.0), "pass".to_owned(), false)
        ]
    );
}

/// The JSON reporter's `checkEvaluated` events carry each score whole.
fn in_events(stdout: &[u8]) {
    let events = events(stdout);
    let scores: Vec<&Value> =
        of_kind(&events, "checkEvaluated").into_iter().filter_map(|event| event["check"].get("score")).collect();
    assert_eq!(scores.len(), 2, "{scores:#?}");
    let (gating, measured) = (scores[0], scores[1]);
    assert_eq!(
        (&gating["scorer"], &gating["value"], &gating["verdict"], &gating["threshold"], &gating["gates"]),
        (&json!("match"), &json!(0.0), &json!("fail"), &json!(1), &json!(true))
    );
    assert_eq!(gating["reason"].as_str(), Some(REASON));
    assert_eq!(
        (&measured["verdict"], &measured["gates"], &measured["threshold"]),
        (&json!("pass"), &json!(false), &Value::Null)
    );
}

/// CTRF carries each score in its checks, `JUnit` as properties and the HTML data with its reason.
fn in_reports(project: &Project) {
    let ctrf: Value = serde_json::from_slice(&fs::read(project.path().join("out/ctrf.json")).unwrap()).unwrap();
    let checks = &ctrf["results"]["tests"][0]["extra"]["checks"];
    let in_ctrf: Vec<&Value> = checks.as_array().unwrap().iter().filter_map(|check| check.get("score")).collect();
    assert_eq!(in_ctrf.iter().map(|score| &score["verdict"]).collect::<Vec<_>>(), [&json!("fail"), &json!("pass")]);

    let junit = fs::read_to_string(project.path().join("out/junit.xml")).unwrap();
    for property in [
        r#"name="score.namesRome" value="0""#,
        r#"name="score.namesRome.verdict" value="fail""#,
        r#"name="score.namesParis" value="1""#,
        r#"name="score.namesParis.scorer" value="match""#,
    ] {
        assert!(junit.contains(property), "{property} in {junit}");
    }

    let mut written = Vec::new();
    files(&project.path().join("out/data"), &mut written);
    let html = written.iter().any(|(_, text)| text.contains(r#""reason":"the answer does not match \"Rome\""#));
    assert!(html, "the HTML data has the reason: {written:#?}");
}

/// A stored score's label, value, verdict and gates (D1208).
type Stored = (String, Option<f64>, String, bool);

/// Each stored score, in the order the run stored them.
fn stored(project: &Project) -> Vec<Stored> {
    let db = rusqlite::Connection::open(project.path().join(".vibranium/history.db")).unwrap();
    let mut rows =
        db.prepare("SELECT path, score, verdict, gates FROM checks WHERE verdict IS NOT NULL ORDER BY rowid").unwrap();
    let read = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).unwrap();
    read.map(Result::unwrap).collect()
}
