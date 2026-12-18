use serde_json::{Number, Value, json};
use vc_model::{CheckKind, CheckResult, Origin, ScoreSpec, ScorerName, TemplateValue, Verdict};

use super::settle;
use crate::fixture;
use crate::score::Scored;

/// A `judge` entry with `threshold` and `weight`.
fn spec(threshold: Option<f64>, weight: u8) -> ScoreSpec {
    ScoreSpec {
        scorer: ScorerName::Judge,
        of: TemplateValue::String(fixture::literal("${response.ai.text}")),
        config: indexmap::IndexMap::new(),
        threshold: threshold.and_then(Number::from_f64),
        weight: weight.into(),
        model: None,
        plugin: None,
    }
}

/// The check `evaluate` leaves pending for a model score.
fn pending() -> CheckResult {
    CheckResult {
        kind: CheckKind::Score,
        target: None,
        origin: Origin::Action(vc_model::ActionId::new(0)),
        span: fixture::span(),
        passed: false,
        expected: Value::Null,
        actual: None,
        diff: None,
        error: Some("the model scorer did not run".to_owned()),
        code: Some("V5146".to_owned()),
        score: None,
    }
}

fn settled(spec: &ScoreSpec, scored: Scored, threshold: f64) -> CheckResult {
    let mut result = pending();
    settle(&mut result, spec, (scored, threshold));
    result
}

fn value(score: f64) -> Scored {
    Scored::Value { score, reason: "pass: fine (judges#strict)".to_owned(), raw: json!({"judge": {"calls": 1}}) }
}

#[test]
fn a_score_at_or_over_the_threshold_holds_and_one_under_it_fails_with_v5145() {
    let passed = settled(&spec(Some(0.75), 1), value(0.75), 0.75);
    assert_eq!((passed.passed, passed.code, passed.error), (true, None, None));
    assert_eq!((passed.expected, passed.actual), (json!({"$gte": 0.75}), Some(json!(0.75))));
    let score = passed.score.unwrap();
    assert_eq!((score.verdict, score.reason.as_str()), (Verdict::Pass, "pass: fine (judges#strict)"));
    let failed = settled(&spec(Some(0.75), 1), value(0.5), 0.75);
    assert_eq!((failed.passed, failed.code.as_deref()), (false, Some("V5145")));
}

#[test]
fn a_gating_unknown_holds_with_v5147_and_no_value() {
    let unknown = Scored::Unknown { reason: "unknown: the budget is spent".to_owned(), raw: json!({}) };
    let result = settled(&spec(Some(1.0), 1), unknown, 1.0);
    assert_eq!((result.passed, result.code.as_deref(), result.error), (true, Some("V5147"), None));
    assert_eq!((result.actual, result.score.map(|score| score.verdict)), (Some(Value::Null), Some(Verdict::Unknown)));
}

#[test]
fn an_error_fails_a_gating_entry_with_v5146_and_only_reports_a_measured_one() {
    let error = || Scored::Error("`judges#strict`: it answered 500".to_owned());
    let gating = settled(&spec(Some(1.0), 1), error(), f64::NAN);
    assert_eq!(
        (gating.passed, gating.code.as_deref(), gating.error.as_deref()),
        (false, Some("V5146"), Some("`judges#strict`: it answered 500"))
    );
    assert_eq!(gating.expected, json!({"$gte": 1.0}));
    let measured = settled(&spec(None, 1), error(), f64::NAN);
    assert_eq!((measured.passed, measured.code, measured.expected), (true, None, Value::Null));
}

#[test]
fn a_plugin_score_is_named_after_its_scorer_not_the_plugin_facet() {
    let plugin = vc_model::PluginScoreRef {
        plugin: "guard".to_owned(),
        name: "toxicity".to_owned(),
        of: vc_model::PluginScorerOf::Text,
    };
    let entry = ScoreSpec { scorer: ScorerName::Plugin, plugin: Some(plugin), ..spec(Some(0.5), 1) };
    let result = settled(&entry, value(0.9), 0.5);
    assert_eq!(result.score.map(|score| score.scorer).as_deref(), Some("toxicity"));
}
