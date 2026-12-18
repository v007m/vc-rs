use serde_json::{Map, Value, json};
use vc_model::{CheckKind, CheckResult, Origin, RubricInput, RubricOutput, Score, Verdict};

use super::super::judge::RubricJudge;
use super::super::judge::testing::rubric;
use super::super::{ModelInput, ModelScorer};
use super::{detailed, over_budget, unjudged, unweighed};
use crate::action::Reply;
use crate::score::Scored;
use crate::{AiAnswer, AiUsage, Redactor, fixture};

/// A reply that answered `model` (or none) with `tokens` in and 5 out, costing `cost`.
fn reply(model: Option<&str>, tokens: u64, cost: Option<u64>) -> Reply {
    let usage = AiUsage { input_tokens: Some(tokens), output_tokens: Some(5), ..AiUsage::default() };
    let answer = AiAnswer { model: model.map(str::to_owned), usage, ..AiAnswer::default() };
    Reply { answer, cost, sent_model: Some("judge-model-sent".to_owned()) }
}

fn judged(reason: &str) -> Scored {
    Scored::Value { score: 1.0, reason: reason.to_owned(), raw: json!({"judge": {"rubric": "harmfulness"}}) }
}

#[test]
fn the_driver_names_the_api_and_adds_the_model_calls_cost_and_tokens() {
    let replies = [reply(Some("gpt-judge-2025"), 100, Some(1_000_000)), reply(None, 50, None)];
    let Scored::Value { reason, raw, .. } = detailed(judged("pass: fine"), "judges#strict", &replies) else {
        panic!("a value stays a value")
    };
    assert_eq!(reason, "pass: fine (judges#strict)");
    assert_eq!(
        raw["judge"],
        json!({"rubric": "harmfulness", "api": "judges#strict", "model": "gpt-judge-2025", "calls": 2,
            "cached": false, "cost": 0.000_001, "inputTokens": 150, "outputTokens": 10})
    );
}

#[test]
fn without_a_model_or_price_the_sent_model_and_a_null_cost_are_kept() {
    let embedding = Scored::Unknown { reason: "unknown".to_owned(), raw: json!({"embedding": {"cosine": 0.5}}) };
    let Scored::Unknown { reason, raw } = detailed(embedding, "embeddings#small", &[reply(None, 3, None)]) else {
        panic!("an unknown stays unknown")
    };
    assert_eq!(reason, "unknown (embeddings#small)");
    assert_eq!((&raw["embedding"]["model"], &raw["embedding"]["cost"]), (&json!("judge-model-sent"), &Value::Null));
    let error = Scored::Error("`judges#strict`: it answered 500".to_owned());
    assert_eq!(detailed(error.clone(), "judges#strict", &[]), error);
}

#[test]
fn only_a_judge_that_asked_for_logprobs_and_got_none_warns_v5149() {
    let read = |logprobs: &str| Scored::Value {
        score: 1.0,
        reason: String::new(),
        raw: json!({"judge": {"logprobs": logprobs}}),
    };
    let warning = unweighed("scores.relevant", &read("missing")).expect("V5149");
    assert_eq!(warning.code.as_deref(), Some("V5149"));
    assert!(warning.message.starts_with("expect.scores.relevant: "), "{}", warning.message);
    assert_eq!((unweighed("x", &read("weighted")), unweighed("x", &read("text"))), (None, None));
    assert_eq!(unweighed("x", &Scored::Error("no".to_owned())), None);
}

#[test]
fn a_critique_quoting_a_secret_reaches_the_report_masked_and_cut() {
    let secret = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";
    let answer = format!("Critique: it says {secret} {}\nVerdict: fail", "x".repeat(2000));
    let answers = [AiAnswer { text: answer, ..AiAnswer::default() }];
    let (config, rubric) = (Map::new(), rubric(RubricOutput::PassFail, &[RubricInput::Answer]));
    let read = RubricJudge.read(&ModelInput::new(&json!("x"), &config, Some(&rubric)), &answers);
    let Scored::Value { reason, raw, .. } = detailed(read, "judges#strict", &[]) else { panic!("a verdict") };
    let redactor = Redactor::new(&[]);
    redactor.hide_values([secret]);
    let score = Score {
        scorer: "judge".to_owned(),
        value: None,
        verdict: Verdict::Fail,
        reason,
        raw,
        threshold: None,
        weight: 1.into(),
        gates: false,
    };
    let result = CheckResult {
        kind: CheckKind::Score,
        target: None,
        origin: Origin::Action(vc_model::ActionId::new(0)),
        span: fixture::span(),
        passed: true,
        expected: Value::Null,
        actual: None,
        diff: None,
        error: None,
        code: None,
        score: Some(score),
    };
    let reason = redactor.check(result).score.unwrap().reason;
    assert!(!reason.contains(secret) && reason.contains("••••"), "{reason}");
    let cut = reason.strip_prefix("fail: ").and_then(|reason| reason.strip_suffix(" (judges#strict)")).unwrap();
    assert!(cut.ends_with('…') && cut.chars().count() <= 1001, "{} characters", cut.chars().count());
}

#[test]
fn a_score_the_budget_refused_says_so_in_its_block() {
    let refused = over_budget(unjudged("judge", "the run's judge budget is spent: 2 of 2 calls", "judges#strict"));
    let Scored::Unknown { reason, raw } = refused else { panic!("a refused score is unknown") };
    assert_eq!(reason, "unknown: the run's judge budget is spent: 2 of 2 calls (judges#strict)");
    assert_eq!((&raw["judge"]["budgetSpent"], &raw["judge"]["calls"]), (&json!(true), &json!(0)));
    let load = unjudged("judge", "model scores are not judged in a load run", "judges#strict");
    let Scored::Unknown { raw, .. } = load else { panic!("a load run's score is unknown") };
    assert_eq!(raw["judge"].get("budgetSpent"), None, "only the budget marks a score spent");
}
