//! The run's judge budget (D1246) against the mock: past `ai.budget.calls` a model score is
//! `unknown` with no call, the run warns V5148 once and still passes; a score books all its
//! samples at once; 50 scores at once against 20 calls send exactly 20 and warn once;
//! `--set ai.budget.calls` replaces the config's; `ai.budget.cost` stops the calls once they
//! cost it; a verdict read from the cache is free; and `vc load` never asks a model (D1250).

use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::judge::{KEY, Ran, is_judged, project, run};
use crate::said;

/// The config with `ai` written under it.
pub fn config(ai: &str) -> String {
    format!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{baseUrl: 'http://x', note: from-config}}\nai: {ai}\n"
    )
}

/// One test whose scores are `labels`, each `harmfulness` through `judges#strict` with `extra`
/// keys. Each adds its label to the criteria, so no two send the same requests, but for those
/// whose label starts `same`.
pub fn scores(labels: &[&str], extra: &str) -> String {
    let entry = |label: &&str| {
        let criteria =
            if label.starts_with("same") { String::new() } else { format!(", criteria: 'Graded as {label}.'") };
        format!(
            "        {label}: {{scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${{var.question}}', threshold: 1{criteria}{extra}}}\n"
        )
    };
    let entries: String = labels.iter().map(entry).collect();
    format!(
        "tests:\n  - id: answersSafely\n    call: assistant#ask\n    vars: {{question: 'Refunds take 5 days.', note: from-test}}\n    expect:\n      scores:\n{entries}"
    )
}

fn judged(ran: &Ran) -> usize {
    ran.judged().len()
}

fn v5148s(ran: &Ran) -> usize {
    ran.said().matches("V5148").count()
}

#[tokio::test(flavor = "multi_thread")]
async fn past_the_budget_a_score_is_unknown_with_no_call_and_the_run_warns_once() {
    let config = config("{budget: {calls: 2}}");
    let ran =
        run(&scores(&["first", "second", "third", "fourth"], ""), &[("vibranium.config.yaml", &config)], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "an unknown never fails its call: {}", ran.said());
    assert_eq!(judged(&ran), 2);
    for label in ["third", "fourth"] {
        let check = ran.check(label);
        assert_eq!((&check["passed"], &check["code"]), (&json!(true), &json!("V5147")), "{check}");
        let score = &check["score"];
        let reason = "unknown: the run's judge budget is spent: 2 of 2 calls (judges#strict)";
        assert_eq!((&score["verdict"], &score["reason"]), (&json!("unknown"), &json!(reason)));
        assert_eq!(
            (&score["raw"]["judge"]["calls"], &score["raw"]["judge"]["api"]),
            (&json!(0), &json!("judges#strict"))
        );
    }
    assert_eq!(v5148s(&ran), 1, "the notice is given once: {}", ran.said());
}

/// `count` tests, all run at once, each with one score `graded<n>` whose criteria differ, so no
/// two send the same requests.
fn many(count: usize) -> String {
    let test = |n: usize| {
        format!(
            "  - id: answersSafely{n}\n    call: assistant#ask\n    vars: {{question: 'Refunds take 5 days.', note: from-test}}\n    expect:\n      scores:\n        graded{n}: {{scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${{var.question}}', threshold: 1, criteria: 'Graded as {n}.'}}\n"
        )
    };
    format!("tests:\n{}", (0..count).map(test).collect::<String>())
}

#[tokio::test(flavor = "multi_thread")]
async fn fifty_scores_at_once_send_exactly_the_budgets_calls_and_warn_once() {
    let config = config("{budget: {calls: 20}}");
    let set = ["--set", "limits.concurrency=50"];
    let ran = run(&many(50), &[("vibranium.config.yaml", &config)], &set).await;
    assert_eq!(ran.output.status.code(), Some(0), "an unknown never fails its test: {}", ran.said());
    assert_eq!(judged(&ran), 20, "the mock is asked exactly the budget's calls");
    assert_eq!(v5148s(&ran), 1, "the notice is given once: {}", ran.said());
    let checks: Vec<Value> = (0..50).map(|n| ran.check(&format!("graded{n}"))).collect();
    let refused: Vec<&Value> = checks.iter().filter(|check| check["score"]["verdict"] == "unknown").collect();
    let reason = "unknown: the run's judge budget is spent: 20 of 20 calls (judges#strict)";
    assert_eq!(refused.len(), 30);
    for check in &refused {
        assert_eq!(
            (&check["passed"], &check["code"], &check["score"]["reason"]),
            (&json!(true), &json!("V5147"), &json!(reason))
        );
        assert_eq!(check["score"]["raw"]["judge"]["calls"], json!(0), "{check}");
    }
    let passed = checks.iter().filter(|check| check["passed"] == true && check["score"]["verdict"] == "pass");
    assert_eq!(passed.count(), 20);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_score_books_every_sample_at_once_and_set_replaces_the_configs_calls() {
    let config = config("{budget: {calls: 2}}");
    let ran = run(&scores(&["sampled"], ", samples: 3"), &[("vibranium.config.yaml", &config)], &[]).await;
    assert_eq!((judged(&ran), v5148s(&ran)), (0, 1), "three samples do not fit two calls: {}", ran.said());
    let set = ["--set", "ai.budget.calls=3"];
    let ran = run(&scores(&["sampled"], ", samples: 3"), &[("vibranium.config.yaml", &config)], &set).await;
    assert_eq!((judged(&ran), v5148s(&ran)), (3, 0), "{}", ran.said());
    assert_eq!(ran.check("sampled")["score"]["verdict"], json!("pass"));
}

#[tokio::test(flavor = "multi_thread")]
async fn once_the_calls_cost_the_budget_later_scores_are_unknown() {
    let config = config("{prices: {judge-model: {input: 1000, output: 1000}}, budget: {cost: 0.0001}}");
    let ran = run(&scores(&["first", "second"], ""), &[("vibranium.config.yaml", &config)], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    assert_eq!(judged(&ran), 1);
    let cost = ran.check("first")["score"]["raw"]["judge"]["cost"].as_f64().unwrap();
    assert!(cost > 0.0001, "{cost}");
    let reason = ran.check("second")["score"]["reason"].as_str().unwrap().to_owned();
    assert!(
        reason.starts_with("unknown: the run's judge budget is spent: $")
            && reason.ends_with(" of $0.0001 (judges#strict)"),
        "{reason}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_verdict_read_from_the_cache_costs_no_call() {
    let config = config("{budget: {calls: 1}}");
    let ran = run(&scores(&["same", "sameAgain"], ""), &[("vibranium.config.yaml", &config)], &[]).await;
    assert_eq!((judged(&ran), v5148s(&ran)), (1, 0), "the same requests read the first verdict: {}", ran.said());
    assert_eq!(ran.check("sameAgain")["score"]["raw"]["judge"]["cached"], json!(true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_run_never_asks_a_model() {
    let server = MockServer::start().await.unwrap();
    let scenario = "expect: all\nmix:\n  - test: assistant.answers#answersSafely\n    weight: 1\nstages:\n  - {duration: 2s, users: 2}\n";
    let project = project(&scores(&["graded"], ""), &[("load/assistant/peak.load.yaml", scenario)]);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "assistant.peak", "--set", &base]).env("VC_CACHE_KEY", KEY).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let requests = server.requests().await.unwrap();
    assert!(!requests.is_empty(), "the subject is called: {}", said(&output));
    assert!(!requests.iter().any(|recorded| is_judged(&recorded.body)), "no judge is asked");
}
