//! The AI load view end to end (D1393): under `expect: all`, `vc load` reports each mix test's
//! score labels, measured-only ones included, with their mean, percentiles and pass rate, a judge
//! label as `unknown` since no judge is asked under load, and the test's `ai` calls beside them.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::loop_tools::CONFIG;
use crate::{Project, said};

/// `helpdesk#chat`, which the mock echoes, and `judges#strict`.
const APIS: [(&str, &str); 2] = [
    (
        "services/helpdesk/helpdesk.api.yaml",
        "baseUrl: ${var.baseUrl}\nai: {format: openai-chat}\napis:\n  - id: chat\n    method: POST\n    path: /v1/chat/completions\n    body: {model: gpt-4o, messages: [{role: user, content: hi there}]}\n",
    ),
    (
        "services/judges/judges.api.yaml",
        "baseUrl: ${var.baseUrl}\nai: {format: openai-chat}\napis:\n  - id: strict\n    method: POST\n    path: /v1/chat/completions\n    body: {model: judge-model, messages: '${prompt.messages}'}\n",
    ),
];

const TESTS: &str = "\
tests:
  - id: greets
    call: helpdesk#chat
    expect:
      scores:
        saysHi: {scorer: match, mode: contains, value: hi}
        close: {scorer: similarity, value: 'echo: hi'}
        graded: {scorer: judge, judge: judges#strict, rubric: harmfulness, question: hi there}
";

/// Runs `helpdesk.peak` over [`TESTS`] with `expect`, giving `vc load --json`'s report and the
/// console text.
async fn load(expect: &str) -> (Value, String) {
    let server = MockServer::start().await.unwrap();
    let scenario = format!(
        "mix:\n  - test: helpdesk.talk#greets\n    weight: 1\nstages:\n  - {{duration: 2s, users: 2}}\n{expect}"
    );
    let files = [
        CONFIG,
        APIS[0],
        APIS[1],
        ("services/helpdesk/talk.test.yaml", TESTS),
        ("load/helpdesk/peak.load.yaml", &scenario),
    ];
    let project = Project::new(&files);
    let base = format!("vars.baseUrl={}", server.base_url());
    let json = project.vc(&["load", "helpdesk.peak", "--set", &base, "--json"]).output().unwrap();
    assert_eq!(json.status.code(), Some(0), "{}", said(&json));
    let text = project.vc(&["load", "helpdesk.peak", "--set", &base]).output().unwrap();
    (serde_json::from_slice(&json.stdout).unwrap(), said(&text))
}

#[tokio::test(flavor = "multi_thread")]
async fn under_expect_all_each_score_label_gets_its_distribution_and_a_judge_is_unknown() {
    let (report, console) = load("expect: all\n").await;
    let test = &report["tests"][0];
    let iterations = test["iterations"].as_u64().unwrap_or(0);
    assert!(iterations > 0, "{report:#}");
    let scores = test["scores"].as_array().cloned().unwrap_or_default();
    let labels: Vec<&str> = scores.iter().filter_map(|score| score["label"].as_str()).collect();
    assert_eq!(labels, ["close", "graded", "saysHi"], "{report:#}");
    let says_hi = &scores[2];
    assert_eq!(
        (&says_hi["samples"], &says_hi["mean"], &says_hi["p95"]),
        (&test["iterations"], &Value::from(1.0), &Value::from(1.0))
    );
    assert_eq!((&says_hi["passRate"], &says_hi["unknown"]), (&Value::from(1.0), &Value::from(0)));
    let graded = &scores[1];
    assert_eq!(
        (&graded["mean"], &graded["passRate"], &graded["unknown"]),
        (&Value::Null, &Value::Null, &test["iterations"])
    );
    assert!(scores[0]["mean"].as_f64().is_some_and(|mean| mean > 0.0 && mean < 1.0), "{report:#}");
    assert_eq!(test["ai"]["calls"], test["iterations"], "one model call an iteration: {report:#}");
    let spread = " · mean 1.00 · p50 1.00 · p95 1.00 · p99 1.00 · pass 100.0%";
    assert!(console.contains("  score saysHi · ") && console.contains(spread), "{console}");
    assert!(console.contains("  score graded · ") && console.contains(" unknown\n"), "{console}");
}

#[tokio::test(flavor = "multi_thread")]
async fn under_the_default_expect_api_no_score_runs_so_none_is_shown() {
    let (report, console) = load("").await;
    assert_eq!(report["tests"][0]["scores"], Value::Array(Vec::new()), "{report:#}");
    assert!(!console.contains("  score "), "{console}");
}
