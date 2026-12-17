//! `toolCalls` and `trajectory` scores (D1201, D1202) against the mock's model route, which with
//! `?tools=all` calls each declared tool in order with `{"q": <the last user text>}`.

use std::process::Output;

use serde_json::json;

use crate::scores::{each_fails_with_v5145, run_over};
use crate::{events, of_kind, said};

/// `assistant#plan` declares `search` and `lookup` and gets a call to each; `assistant#ask`
/// declares none and gets text.
const APIS: &str = "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: plan
    method: POST
    path: /v1/chat/completions
    query: {tools: all}
    body:
      model: gpt-4o-mini
      tools: [{type: function, function: {name: search}}, {type: function, function: {name: lookup}}]
      messages: [{role: user, content: '${var.question}'}]
  - id: ask
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: hello}]}
";

/// Every entry gates and is met by the mock's two calls.
const PASSING: &str = "\
tests:
  - id: plansTheTrip
    call: assistant#plan
    vars: {question: Weather in Paris}
    expect:
      scores:
        bothCalls: {scorer: toolCalls, expected: [{name: lookup}, {name: search, args: {q: [weather in paris]}}], threshold: 1}
        inPlace:
          scorer: toolCalls
          order: strict
          expected: [{name: search, args: {q: 'Weather in Paris', limit: ['', 10]}}, {name: lookup}]
          threshold: 1
        searchFirst: {scorer: toolCalls, expected: [search], allowExtra: true, threshold: 1}
        sameRun: {scorer: trajectory, expected: [search, lookup], threshold: 1}
        holdsSearch: {scorer: trajectory, mode: superset, expected: [search], threshold: 1}
        halfExpected: {scorer: trajectory, mode: recall, expected: [search, book], threshold: 0.5}
  - id: answersInText
    call: assistant#ask
    expect:
      scores:
        noCall: {scorer: toolCalls, expected: [], threshold: 1}
";

/// Runs `tests` over [`APIS`] against a mock of its own.
async fn run(tests: &str, args: &[&str]) -> Output {
    run_over(APIS, tests, args).await
}

#[tokio::test(flavor = "multi_thread")]
async fn tool_calls_and_trajectory_pass_their_call_when_the_calls_meet_them() {
    let output = run(PASSING, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_argument_an_extra_call_or_a_wrong_order_fails_with_v5145() {
    let swaps = [
        ("[weather in paris]", "[weather in rome]"),
        ("expected: [search], allowExtra: true", "expected: [search]"),
        ("expected: [search, lookup], threshold", "expected: [lookup, search], threshold"),
        ("expected: [search, book], threshold: 0.5", "expected: [search, book], threshold: 0.6"),
        ("expected: [], threshold", "expected: [search], threshold"),
    ];
    each_fails_with_v5145(APIS, PASSING, &swaps).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_json_report_shows_each_score_and_a_measured_miss_never_fails() {
    let tests = PASSING
        .replace("[weather in paris]", "[weather in rome]")
        .replace("threshold: 1}\n        inPlace", "weight: 0}\n        inPlace");
    let output = run(&tests, &["--reporter", "json"]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let events = events(&output.stdout);
    let checks: Vec<_> = of_kind(&events, "checkEvaluated").into_iter().map(|event| &event["check"]).collect();
    let named = |key: &str| checks.iter().find(|check| check["key"] == key).copied().unwrap();
    let missed = named("scores.bothCalls");
    assert_eq!(
        (&missed["passed"], &missed["expected"], &missed["actual"]),
        (&json!(true), &json!({"$gte": 1.0}), &json!(0.0))
    );
    let recall = named("scores.halfExpected");
    assert_eq!(
        (&recall["passed"], &recall["expected"], &recall["actual"]),
        (&json!(true), &json!({"$gte": 0.5}), &json!(0.5))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn calls_that_are_not_a_list_fail_a_gate_with_v5146() {
    let tests = PASSING.replace(
        "expected: [search, lookup], threshold: 1}",
        "of: '${response.ai.text}', expected: [search], threshold: 1}",
    );
    let output = run(&tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5146") && shown.contains("`of` is not a list of tool calls"), "{shown}");
}
