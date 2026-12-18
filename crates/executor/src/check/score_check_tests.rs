use std::sync::Arc;

use serde_json::{Map, Number, Value, json};
use vc_diagnostics::Code;
use vc_model::{Check, CheckKind, CheckResult, Matcher, Origin, Path, ScoreSpec, ScorerName, Segment, TemplateValue};
use vc_template::RenderError;

use super::testing::span;
use super::{Arguments, Judge, MatcherRegistry, Subject, evaluate, verdict};
use crate::fixture;
use crate::score::{ScoreInput, Scored, Scorer};

/// Renders literal texts, numbers and lists, as the entries here hold.
struct Literals;

impl Arguments for Literals {
    fn render(&self, value: &TemplateValue) -> Result<Value, RenderError> {
        Ok(match value {
            TemplateValue::Number(number) => Value::Number(number.clone()),
            TemplateValue::List(items) => {
                Value::Array(items.iter().map(|item| self.render(item)).collect::<Result<_, _>>()?)
            }
            TemplateValue::String(text) => match text.parts.as_slice() {
                [vc_model::Part::Literal(text)] => json!(text),
                _ => return Err(RenderError::missing("not a literal")),
            },
            _ => return Err(RenderError::missing("not a literal")),
        })
    }
}

/// A `match` of `of` against `Paris`, with `threshold` and `weight`.
fn paris(of: TemplateValue, threshold: Option<f64>, weight: u8) -> ScoreSpec {
    let config = std::iter::once(("value".to_owned(), TemplateValue::String(fixture::literal("Paris")))).collect();
    ScoreSpec {
        scorer: ScorerName::Match,
        of,
        config,
        threshold: threshold.and_then(Number::from_f64),
        weight: weight.into(),
        model: None,
        plugin: None,
    }
}

fn answer(text: &str) -> TemplateValue {
    TemplateValue::String(fixture::literal(text))
}

fn entry(label: &str, spec: ScoreSpec) -> Check {
    let target = Some(Path { segments: vec![Segment::Key(label.to_owned())] });
    let origin = Origin::Action(vc_model::ActionId::new(0));
    Check { kind: CheckKind::Score, target, matcher: Matcher::Score(Box::new(spec)), origin, span: span() }
}

fn judged(registry: &MatcherRegistry, checks: &[Check]) -> Vec<CheckResult> {
    let response = json!({"status": 200});
    evaluate(&Judge::new(registry, &Literals), checks, Subject { response: &response, size: 0 })
}

fn one(spec: ScoreSpec) -> CheckResult {
    judged(&MatcherRegistry::standard(), &[entry("namesParis", spec)]).remove(0)
}

fn verdict_of(result: &CheckResult) -> vc_model::Verdict {
    result.score.as_ref().map(|score| score.verdict).expect("a score check carries its score")
}

#[test]
fn a_measured_only_miss_holds_and_keeps_its_fail_verdict_against_the_default_threshold() {
    let result = one(paris(answer("Rome"), None, 1));
    assert_eq!((result.passed, result.code.as_deref(), verdict_of(&result)), (true, None, vc_model::Verdict::Fail));
    assert_eq!(result.expected, json!({"$gte": 1}), "the default threshold is in force");
    assert_eq!(result.actual, Some(json!(0.0)));
    let score = result.score.unwrap();
    assert_eq!((score.threshold, score.gates, score.scorer.as_str()), (None, false, "match"));
}

#[test]
fn a_gating_miss_fails_with_v5145_and_reads_gte_with_the_reason() {
    let results = judged(&MatcherRegistry::standard(), &[entry("namesParis", paris(answer("Rome"), Some(1.0), 1))]);
    assert_eq!((results[0].passed, results[0].code.clone()), (false, Some(Code::V5145.to_string())));
    let failure = verdict(&results).unwrap();
    assert_eq!(failure.code, Some(Code::V5145.to_string()));
    let message = r#"expect.scores.namesParis: expected {"$gte":1.0}, got 0 (the answer does not match "Paris""#;
    assert!(failure.message.starts_with(message), "{}", failure.message);
    assert!(!failure.message.contains("Rome"), "the reason never quotes the answer");
}

#[test]
fn a_gating_hit_passes() {
    let result = one(paris(answer("Paris"), Some(1.0), 1));
    assert_eq!((result.passed, verdict_of(&result), result.actual), (true, vc_model::Verdict::Pass, Some(json!(1.0))));
}

#[test]
fn a_gating_error_fails_with_v5146_and_a_measured_only_one_is_only_reported() {
    let list = TemplateValue::List(vec![answer("Paris")]);
    let result = one(paris(list.clone(), Some(1.0), 1));
    assert_eq!((result.passed, result.code.clone()), (false, Some(Code::V5146.to_string())));
    assert_eq!((verdict_of(&result), result.actual.clone()), (vc_model::Verdict::Error, Some(Value::Null)));
    assert_eq!(result.error.as_deref(), Some("`of` is a list; a text scorer reads text"));
    assert_eq!(result.score.and_then(|score| score.value), None);
    let measured = one(paris(list, None, 1));
    assert_eq!((verdict_of(&measured), measured.passed, measured.error), (vc_model::Verdict::Error, true, None));
}

#[test]
fn weight_0_makes_an_entry_with_a_threshold_measured_only() {
    let result = one(paris(answer("Rome"), Some(1.0), 0));
    assert_eq!((result.passed, verdict_of(&result)), (true, vc_model::Verdict::Fail));
    assert!(!result.score.unwrap().gates);
}

#[test]
fn the_call_fails_on_the_first_gating_entry_and_skips_the_measured_ones() {
    let checks =
        [entry("measured", paris(answer("Rome"), None, 1)), entry("gating", paris(answer("Rome"), Some(1.0), 1))];
    let failure = verdict(&judged(&MatcherRegistry::standard(), &checks)).unwrap();
    assert!(failure.message.starts_with("expect.scores.gating:"), "{}", failure.message);
}

#[test]
fn a_scorer_no_registry_holds_is_v5146() {
    let result = judged(&MatcherRegistry::default(), &[entry("namesParis", paris(answer("Paris"), Some(1.0), 1))]);
    assert_eq!(result[0].code, Some(Code::V5146.to_string()));
    assert_eq!(result[0].error.as_deref(), Some("no scorer is registered as `match`"));
}

/// Gives every answer the same score.
#[derive(Debug)]
struct Fixed(f64);

impl Scorer for Fixed {
    fn default_threshold(&self, _: &Map<String, Value>) -> f64 {
        0.5
    }

    fn score(&self, _: &ScoreInput<'_>) -> Scored {
        Scored::Value { score: self.0, reason: "fixed".to_owned(), raw: Value::Null }
    }
}

#[test]
fn a_registered_scorer_is_clamped_to_0_to_1_and_judged_against_the_threshold_in_force() {
    let scored = |score: f64, threshold: Option<f64>| {
        let registry = MatcherRegistry::standard().with_scorer("match", Arc::new(Fixed(score)));
        judged(&registry, &[entry("namesParis", paris(answer("x"), threshold, 1))]).remove(0)
    };
    let over = scored(1.5, Some(0.9));
    assert_eq!((over.passed, over.actual), (true, Some(json!(1.0))));
    let default = scored(0.4, None);
    assert_eq!((verdict_of(&default), default.expected), (vc_model::Verdict::Fail, json!({"$gte": 0.5})));
    let error = scored(f64::NAN, Some(0.5));
    assert_eq!((error.code.as_deref(), error.error.as_deref()), (Some("V5146"), Some("the scorer gave no number")));
}

/// Never decides, as a model judge that could not tell.
#[derive(Debug)]
struct Undecided;

impl Scorer for Undecided {
    fn default_threshold(&self, _: &Map<String, Value>) -> f64 {
        0.75
    }

    fn score(&self, _: &ScoreInput<'_>) -> Scored {
        Scored::Unknown { reason: "the judge answered `unknown`".to_owned(), raw: json!({"judge": {"calls": 1}}) }
    }
}

#[test]
fn an_unknown_score_keeps_its_reason_and_detail_with_no_value_and_the_threshold_in_force() {
    let registry = MatcherRegistry::standard().with_scorer("match", Arc::new(Undecided));
    let result = judged(&registry, &[entry("namesParis", paris(answer("x"), None, 1))]).remove(0);
    assert_eq!((verdict_of(&result), result.actual.clone()), (vc_model::Verdict::Unknown, Some(Value::Null)));
    assert_eq!(result.expected, json!({"$gte": 0.75}));
    let score = result.score.unwrap();
    assert_eq!(
        (score.reason.as_str(), score.raw, score.value),
        ("the judge answered `unknown`", json!({"judge": {"calls": 1}}), None)
    );
}

#[test]
fn a_gating_unknown_score_holds_its_call_and_warns_with_v5147() {
    let registry = MatcherRegistry::standard().with_scorer("match", Arc::new(Undecided));
    let result = judged(&registry, &[entry("namesParis", paris(answer("x"), Some(1.0), 1))]).remove(0);
    assert_eq!(
        (result.passed, result.code.as_deref(), verdict_of(&result)),
        (true, Some("V5147"), vc_model::Verdict::Unknown)
    );
    assert_eq!((verdict(std::slice::from_ref(&result)), result.error), (None, None));
}

#[test]
fn a_model_score_is_left_pending_until_its_api_answers() {
    let spec = ScoreSpec { scorer: ScorerName::Judge, ..paris(answer("x"), Some(1.0), 1) };
    let result = one(spec);
    assert_eq!(
        (result.passed, result.code.as_deref(), result.error.as_deref(), result.score),
        (false, Some("V5146"), Some("the model scorer did not run"), None)
    );
}

#[test]
fn a_plugin_score_is_left_pending_until_its_plugin_answers() {
    let plugin = vc_model::PluginScoreRef {
        plugin: "toxicity".to_owned(),
        name: "toxicity".to_owned(),
        of: vc_model::PluginScorerOf::Text,
    };
    let spec = ScoreSpec { scorer: ScorerName::Plugin, plugin: Some(plugin), ..paris(answer("x"), Some(1.0), 1) };
    let result = one(spec);
    assert_eq!(
        (result.passed, result.code.as_deref(), result.error.as_deref(), result.score),
        (false, Some("V5146"), Some("the plugin scorer did not run"), None)
    );
}
