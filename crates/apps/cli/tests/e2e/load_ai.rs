//! `vc load` over an `ai` api (D1177): a scenario streaming the mock's Anthropic route 20 ms a
//! token reads each call's token timings, output tokens and cost, judges thresholds on them, and
//! reports them in the summary and under `ai` in the JSON report, with how many calls had each.

use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::{CONFIG, Project, said};

/// `chat#counter`: an Anthropic stream whose tokens come 20 ms apart.
pub const APIS: (&str, &str) = (
    "services/chat/chat.api.yaml",
    "\
baseUrl: ${var.baseUrl}
apis:
  - id: counter
    type: sse
    method: POST
    path: /v1/messages
    query: {delay: '20'}
    ai: {format: anthropic}
    body: {model: claude-haiku-4-5, max_tokens: 64, stream: true, messages: [{role: user, content: count one two three four}]}
",
);

/// `chat.talk#counts` calls [`APIS`]'s `counter`.
const TESTS: (&str, &str) = ("services/chat/talk.test.yaml", "tests:\n  - id: counts\n    call: chat#counter\n");

/// `vc load chat.peak --json`, two users for two seconds with `thresholds`: the exit code, the
/// JSON report and the summary text.
async fn load(thresholds: &str) -> (Option<i32>, Value, String) {
    let server = MockServer::start().await.unwrap();
    let scenario = format!(
        "mix:\n  - test: chat.talk#counts\n    weight: 1\nstages:\n  - {{duration: 2s, users: 2}}\nthresholds: {{{thresholds}}}\n"
    );
    let project = Project::new(&[CONFIG, APIS, TESTS, ("load/chat/peak.load.yaml", &scenario)]);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "chat.peak", "--set", &base, "--json"]).output().unwrap();
    let report = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{}", said(&output)));
    let text = project.vc(&["load", "chat.peak", "--set", &base]).output().unwrap();
    (output.status.code(), report, String::from_utf8_lossy(&text.stdout).into_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn token_and_cost_thresholds_within_their_limits_pass_and_the_report_counts_each_number() {
    let thresholds = "firstTokenP95: {$lt: 10s}, perTokenP95: {$lt: 500ms}, \
                      outputTokens: {$gt: 0}, cost: {$lt: 1}";
    let (code, report, text) = load(thresholds).await;
    assert_eq!(code, Some(0), "{report:#}");
    let ai = &report["ai"];
    let calls = ai["calls"].as_u64().unwrap_or_default();
    assert!(calls > 0, "{report:#}");
    for counted in ["firstTokenCalls", "perTokenCalls", "outputTokenCalls", "pricedCalls"] {
        assert_eq!(ai[counted], json!(calls), "every streamed call has {counted}: {report:#}");
    }
    assert!(ai["perTokenP95Ms"].as_f64().is_some_and(|ms| ms >= 15.0), "tokens come 20 ms apart: {report:#}");
    assert!(ai["outputTokens"].as_u64().is_some_and(|tokens| tokens >= calls), "{report:#}");
    assert!(ai["cost"].as_f64().is_some_and(|usd| usd > 0.0), "haiku has a built-in price: {report:#}");
    assert!(text.contains(" calls · first token p50 ") && text.contains(" USD ("), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cost_over_its_threshold_exits_3_and_is_shown_in_usd() {
    let (code, report, text) = load("outputTokens: {$gt: 0}, cost: {$lt: 0.000001}").await;
    assert_eq!(code, Some(3), "{report:#}");
    let breaches = report["breaches"].as_array().cloned().unwrap_or_default();
    assert_eq!(breaches.len(), 1, "only the cost breaches: {report:#}");
    assert_eq!((&breaches[0]["metric"], &breaches[0]["unit"]), (&json!("cost"), &json!("usd")), "{report:#}");
    assert!(text.contains("USD ($lt 0.000001 USD)"), "{text}");
}
