//! `expect.scores` with the deterministic scorers (D1192–D1207) against the mock's model route,
//! which answers `echo: <the last user text>`: `match`, `numeric`, `choice` and `similarity` pass and fail
//! their call, a measured-only entry never fails it, a gating entry that cannot score fails with
//! V5146, and an answer the format cannot read gives way to V5143 with no score.

use std::process::Output;

use serde_json::json;
use vc_mock_server::MockServer;

use crate::{CONFIG, Project, events, of_kind, said};

/// `assistant#ask` (`openai-chat`) sends `${var.question}`; `assistant#broken` is answered in
/// a shape `openai-chat` cannot read.
pub const APIS: &str = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: ask
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: '${var.question}'}]}
  - id: broken
    method: POST
    path: /v1/chat/completions
    query: {break: shape}
    body: {model: gpt-4o-mini, messages: [{role: user, content: hello}]}
";

/// The three scorers, each gating and each met by the echoed answer.
const PASSING: &str = "\
tests:
  - id: namesTheCapital
    call: assistant#ask
    vars: {question: The capital of France is Paris.}
    expect:
      scores:
        namesParis: {scorer: match, mode: contains, caseSensitive: false, value: paris, threshold: 1}
        saysItAll: {scorer: match, mode: normalised, value: 'Echo: the capital of France is Paris', threshold: 1}
        followsTheForm: {scorer: match, mode: regex, value: '^echo: .+\\.$', threshold: 1}
  - id: countsTheTotal
    call: assistant#ask
    vars: {question: 'Two boxes of 600 make 1,200 in all'}
    expect:
      scores:
        exact: {scorer: numeric, value: 1200, threshold: 1}
        close: {scorer: numeric, value: 1190, tolerance: 10, threshold: 1}
  - id: picksAnOption
    call: assistant#ask
    vars: {question: 'The answer is (C)'}
    expect:
      scores:
        picksC: {scorer: choice, value: C, threshold: 1}
  - id: restatesThePolicy
    call: assistant#ask
    vars: {question: Refunds take thirty days.}
    expect:
      scores:
        close: {scorer: similarity, value: 'echo: refunds take thirty days', threshold: 0.9}
        sameWords: {scorer: similarity, metric: bleu, value: ['no', 'echo: refunds take thirty days.'], threshold: 1}
        spelt: {scorer: similarity, metric: fuzzy, value: 'Echo: Refunds take 30 days.', threshold: 0.8}
";

/// Runs `tests` over [`APIS`] against a mock of its own.
async fn run(tests: &str, args: &[&str]) -> Output {
    run_over(APIS, tests, args).await
}

/// Runs `tests` over the `assistant` service's `apis` against a mock of its own.
pub async fn run_over(apis: &str, tests: &str, args: &[&str]) -> Output {
    let server = MockServer::start().await.unwrap();
    let files =
        [CONFIG, ("services/assistant/assistant.api.yaml", apis), ("services/assistant/answers.test.yaml", tests)];
    Project::new(&files).run(&server.base_url(), args).output().unwrap()
}

/// Asserts that `passing` over `apis`, with each `(from, to)` swap made, fails its call with V5145.
pub async fn each_fails_with_v5145(apis: &str, passing: &str, swaps: &[(&str, &str)]) {
    for (from, to) in swaps {
        let output = run_over(apis, &passing.replace(from, to), &[]).await;
        let shown = said(&output);
        assert_eq!(output.status.code(), Some(1), "{to}: {shown}");
        assert!(shown.contains("V5145"), "{to}: {shown}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn match_numeric_choice_and_similarity_pass_their_call_when_the_answer_meets_them() {
    let output = run(PASSING, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gating_score_below_its_threshold_fails_its_call_with_v5145() {
    let swaps = [
        ("value: paris", "value: rome"),
        ("value: 1190", "value: 1100"),
        ("value: C,", "value: D,"),
        ("threshold: 0.9", "threshold: 0.95"),
    ];
    each_fails_with_v5145(APIS, PASSING, &swaps).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_measured_only_score_never_fails_its_call() {
    let tests = PASSING
        .replace("value: paris, threshold: 1", "value: rome")
        .replace("value: 1190, tolerance: 10, threshold: 1", "value: 1100, weight: 0");
    let output = run(&tests, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_json_report_shows_each_score_against_the_threshold_in_force() {
    let tests = PASSING.replace("value: paris, threshold: 1", "value: rome");
    let output = run(&tests, &["--reporter", "json"]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let events = events(&output.stdout);
    let checks: Vec<_> = of_kind(&events, "checkEvaluated").into_iter().map(|event| &event["check"]).collect();
    let named = |key: &str| checks.iter().find(|check| check["key"] == key).copied().unwrap();
    let measured = named("scores.namesParis");
    assert_eq!(
        (&measured["passed"], &measured["expected"], &measured["actual"]),
        (&json!(true), &json!({"$gte": 1.0}), &json!(0.0))
    );
    let gating = named("scores.exact");
    assert_eq!(
        (&gating["passed"], &gating["expected"], &gating["actual"]),
        (&json!(true), &json!({"$gte": 1}), &json!(1.0))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gating_score_that_cannot_score_fails_with_v5146() {
    let tests = "\
tests:
  - id: namesTheCapital
    call: assistant#ask
    vars: {question: Paris}
    expect:
      scores:
        namesParis: {scorer: match, of: '${response.ai.toolCalls}', value: Paris, threshold: 1}
";
    let output = run(tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5146"), "{shown}");
    let measured = tests.replace(", threshold: 1", "");
    let output = run(&measured, &[]).await;
    assert_eq!(output.status.code(), Some(0), "a measured-only error is only reported: {}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_the_format_cannot_read_fails_with_v5143_and_no_score() {
    let tests = "\
tests:
  - id: readsTheAnswer
    call: assistant#broken
    expect:
      scores:
        saysHello: {scorer: match, mode: contains, value: hello, threshold: 1}
";
    let output = run(tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5143") && !shown.contains("V5145") && !shown.contains("V5146"), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_similarity_reference_over_the_caps_fails_its_gate_with_v5146() {
    let tests = format!(
        "\
tests:
  - id: restatesThePolicy
    call: assistant#ask
    vars: {{question: Refunds take thirty days.}}
    expect:
      scores:
        close: {{scorer: similarity, metric: fuzzy, value: '{}', threshold: 0.5}}
",
        "x".repeat(8193)
    );
    let output = run(&tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5146") && shown.contains("too long to compare"), "{shown}");
}
