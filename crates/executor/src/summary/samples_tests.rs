use std::time::Duration;

use serde_json::{Number, Value, json};
use vc_model::{
    ActionId, CheckKind, CheckResult, Origin, Path, Pos, Score, Segment, SourceFileId, SourceSpan, Verdict,
};

use super::Collector;
use crate::{AiStats, IterationCall};

fn score(scorer: &str, verdict: Verdict, value: Option<f64>, raw: Value) -> Score {
    Score {
        scorer: scorer.to_owned(),
        value: value.and_then(Number::from_f64),
        verdict,
        reason: String::new(),
        raw,
        threshold: Some(Number::from(1)),
        weight: Number::from(2),
        gates: true,
    }
}

fn check(label: &str, score: Score) -> CheckResult {
    CheckResult {
        kind: CheckKind::Score,
        target: Some(Path { segments: vec![Segment::Key(label.to_owned())] }),
        origin: Origin::Action(ActionId::new(0)),
        span: SourceSpan::new(SourceFileId::new(0), Pos::new(1, 1, 0), Pos::new(1, 1, 0)),
        passed: true,
        expected: json!({"$gte": 1}),
        actual: None,
        diff: None,
        error: None,
        code: None,
        score: Some(score),
    }
}

fn plain(label: &str, verdict: Verdict, value: Option<f64>) -> CheckResult {
    check(label, score("match", verdict, value, Value::Null))
}

fn call(millis: u64, ai: Option<AiStats>) -> IterationCall {
    IterationCall { api: None, status: Some(200), elapsed: Duration::from_millis(millis), ai }
}

#[test]
fn occurrences_combine_all_must_pass_with_the_mean_value() {
    let mut collector = Collector::default();
    collector.hear(&[plain("exact", Verdict::Pass, Some(1.0)), plain("exact", Verdict::Fail, Some(0.0))], &[]);
    collector.hear(&[plain("exact", Verdict::Unknown, None)], &[]);
    let samples = collector.samples();
    let exact = &samples.labels["exact"];
    assert_eq!(exact.verdict, Verdict::Fail, "a fail wins over unknown and pass");
    assert_eq!(exact.value, Number::from_f64(0.5), "the unknown has no value");
    assert_eq!((exact.weight.clone(), exact.gates), (Number::from(2), true));
    assert_eq!(exact.categories, ["pass", "fail", "unknown"], "the verdict words, every occurrence");
}

#[test]
fn an_error_wins_over_unknown_and_a_single_value_is_kept_as_it_is() {
    let mut collector = Collector::default();
    let checks =
        [plain("a", Verdict::Unknown, None), plain("a", Verdict::Error, None), plain("b", Verdict::Pass, Some(0.75))];
    collector.hear(&checks, &[]);
    let samples = collector.samples();
    assert_eq!((samples.labels["a"].verdict, samples.labels["a"].value.clone()), (Verdict::Error, None));
    assert_eq!(samples.labels["b"].value, Number::from_f64(0.75));
}

#[test]
fn only_score_checks_with_a_label_are_samples() {
    let mut collector = Collector::default();
    let mut status = plain("status", Verdict::Pass, Some(1.0));
    status.kind = CheckKind::Status;
    let mut deep = plain("x", Verdict::Pass, Some(1.0));
    deep.target = Some(Path { segments: vec![Segment::Key("x".to_owned()), Segment::Index(0)] });
    let mut unscored = plain("y", Verdict::Pass, Some(1.0));
    unscored.score = None;
    collector.hear(&[status, deep, unscored], &[]);
    assert!(collector.samples().labels.is_empty());
}

#[test]
fn a_choice_category_is_what_it_extracted_or_none() {
    let mut collector = Collector::default();
    let picked = score("choice", Verdict::Pass, Some(1.0), json!({"extracted": "B", "pattern": null, "category": "B"}));
    let none = score("choice", Verdict::Fail, Some(0.0), json!({"extracted": null, "category": null}));
    collector.hear(&[check("pick", picked), check("pick", none)], &[]);
    assert_eq!(collector.samples().labels["pick"].categories, ["B", "none"]);
}

#[test]
fn a_judge_gives_one_category_per_sample() {
    let mut collector = Collector::default();
    let raw = json!({"judge": {"samples": [{"verdict": "yes"}, {"verdict": "no"}, {"verdict": "yes"}]}});
    collector.hear(&[check("graded", score("judge", Verdict::Pass, Some(0.66), raw))], &[]);
    assert_eq!(collector.samples().labels["graded"].categories, ["yes", "no", "yes"]);
}

#[test]
fn a_plugin_scorer_falls_back_to_the_verdict_word() {
    let mut collector = Collector::default();
    collector.hear(&[check("own", score("acme.tone", Verdict::Fail, Some(0.1), json!({"extracted": "x"})))], &[]);
    assert_eq!(collector.samples().labels["own"].categories, ["fail"]);
}

/// A scorer plugin's categories are read from `raw.plugin.categories`, and one that gave none
/// falls back to the verdict word (D1411).
#[test]
fn a_plugin_scorer_s_categories_are_its_own() {
    let mut collector = Collector::default();
    let named = json!({"plugin": {"categories": ["insult", "threat"]}});
    let checks = [
        check("civil", score("toxicity", Verdict::Fail, Some(0.2), named)),
        check("civil", score("toxicity", Verdict::Pass, Some(0.9), json!({"plugin": {"categories": []}}))),
    ];
    collector.hear(&checks, &[]);
    assert_eq!(collector.samples().labels["civil"].categories, ["insult", "threat", "pass"]);
}

#[test]
fn calls_keep_their_time_and_ai_numbers_and_clear_forgets_the_attempt() {
    let mut collector = Collector::default();
    let ai = AiStats {
        first_token: Some(Duration::from_millis(5)),
        per_token: None,
        output_tokens: Some(3),
        cost_pico: Some(7),
    };
    collector.hear(&[plain("a", Verdict::Fail, Some(0.0))], &[call(10, None), call(20, Some(ai))]);
    let samples = collector.samples();
    assert_eq!(samples.calls.iter().map(|call| call.elapsed.as_millis()).collect::<Vec<_>>(), [10, 20]);
    assert_eq!(samples.calls[1].ai, Some(ai));
    collector.clear();
    collector.hear(&[plain("a", Verdict::Pass, Some(1.0))], &[call(30, None)]);
    let samples = collector.samples();
    assert_eq!((samples.labels["a"].verdict, samples.calls.len()), (Verdict::Pass, 1), "the last attempt wins");
}
