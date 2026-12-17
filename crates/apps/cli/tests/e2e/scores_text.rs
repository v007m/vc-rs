//! `constraints` scores (D1203) against the mock's model route, which answers
//! `echo: <the last user text>`.

use serde_json::json;

use crate::scores::{APIS, each_fails_with_v5145, run_over};
use crate::{events, of_kind, said};

/// Every entry gates and is met by the echoed answer; `startsLoosely` only under `loose`.
const PASSING: &str = "\
tests:
  - id: keepsItShort
    call: assistant#ask
    vars: {question: 'Refunds take 30 days. Any questions?'}
    expect:
      scores:
        fitsTheForm:
          scorer: constraints
          words: {min: 3, max: 10}
          sentences: 2
          paragraphs: 1
          includes: [refunds, 30 days]
          excludes: [guarantee]
          noCommas: true
          startsWith: 'echo:'
          endsWith: questions?
          threshold: 1
        halfLower: {scorer: constraints, case: lower, bullets: 0, threshold: 0.5}
  - id: boldsTheTopic
    call: assistant#ask
    vars: {question: '**Refunds** take 30 days.'}
    expect:
      scores:
        startsLoosely: {scorer: constraints, startsWith: 'echo: refunds', loose: true, threshold: 1}
";

#[tokio::test(flavor = "multi_thread")]
async fn constraints_pass_their_call_when_the_answer_follows_them() {
    let output = run_over(APIS, PASSING, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missed_constraint_fails_its_call_with_v5145() {
    let swaps = [
        ("max: 10}", "max: 5}"),
        ("excludes: [guarantee]", "excludes: [days]"),
        ("threshold: 0.5", "threshold: 0.6"),
        ("loose: true", "loose: false"),
    ];
    each_fails_with_v5145(APIS, PASSING, &swaps).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_json_report_shows_the_share_followed_and_a_measured_miss_never_fails() {
    let tests = PASSING
        .replace(
            "noCommas: true\n          startsWith: 'echo:'\n          endsWith: questions?\n          threshold: 1",
            "noCommas: true\n          startsWith: 'echo:'\n          endsWith: questions?\n          weight: 0",
        )
        .replace("max: 10}", "max: 5}");
    let output = run_over(APIS, &tests, &["--reporter", "json"]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let events = events(&output.stdout);
    let checks: Vec<_> = of_kind(&events, "checkEvaluated").into_iter().map(|event| &event["check"]).collect();
    let named = |key: &str| checks.iter().find(|check| check["key"] == key).copied().unwrap();
    let measured = named("scores.fitsTheForm");
    assert_eq!((&measured["passed"], &measured["actual"]), (&json!(true), &json!(0.875)));
    let half = named("scores.halfLower");
    assert_eq!(
        (&half["passed"], &half["expected"], &half["actual"]),
        (&json!(true), &json!({"$gte": 0.5}), &json!(0.5))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_not_text_fails_a_gate_with_v5146() {
    let tests = PASSING.replace("case: lower, bullets: 0", "of: '${response.ai.toolCalls}', case: lower");
    let output = run_over(APIS, &tests, &[]).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5146") && shown.contains("`of` is a list; a text scorer reads text"), "{shown}");
}
