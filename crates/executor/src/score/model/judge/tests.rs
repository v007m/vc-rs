use serde_json::{Map, Value, json};
use vc_model::{Rubric, RubricInput, RubricLabel, RubricOutput};

use super::testing::rubric;
use super::{RubricJudge, rubric_hash};
use crate::AiAnswer;
use crate::score::Scored;
use crate::score::model::{ModelInput, ModelScorer};

fn config(keys: &Value) -> Map<String, Value> {
    keys.as_object().cloned().unwrap_or_default()
}

fn answers(texts: &[&str]) -> Vec<AiAnswer> {
    texts.iter().map(|text| AiAnswer { text: (*text).to_owned(), ..AiAnswer::default() }).collect()
}

fn pass_fail() -> Rubric {
    rubric(RubricOutput::PassFail, &[RubricInput::Answer])
}

fn preference() -> Rubric {
    let label = |word: &str, score: f64| RubricLabel { word: word.to_owned(), score };
    let labels = vec![label("a", 1.0), label("tie", 0.5), label("b", 0.0)];
    rubric(RubricOutput::Labels { labels }, &[RubricInput::Question, RubricInput::Answer])
}

/// The calls, the samples and the prompts.
type Asked = (usize, u32, Vec<Value>);

fn asked(rubric: &Rubric, keys: &Value) -> Result<Asked, String> {
    let config = config(keys);
    let asks = RubricJudge.ask(&ModelInput::new(&json!("Refunds take 30 days."), &config, Some(rubric)))?;
    Ok((asks.calls(), asks.samples, asks.prompts))
}

fn read(rubric: &Rubric, keys: &Value, texts: &[&str]) -> Scored {
    let config = config(keys);
    RubricJudge.read(&ModelInput::new(&json!("Refunds take 30 days."), &config, Some(rubric)), &answers(texts))
}

#[test]
fn a_single_score_asks_once_per_sample_and_pairwise_twice() {
    let (calls, samples, prompts) = asked(&pass_fail(), &json!({})).expect("asks");
    assert_eq!((calls, samples, prompts.len()), (1, 1, 1));
    assert!(prompts[0]["user"].as_str().is_some_and(|user| user.contains("Refunds take 30 days.")));
    let (calls, samples, _) = asked(&pass_fail(), &json!({"samples": 3})).expect("asks");
    assert_eq!((calls, samples), (3, 3));
    let keys = json!({"mode": "pairwise", "question": "How long?", "against": "14 days.", "samples": "2"});
    let (calls, samples, prompts) = asked(&preference(), &keys).expect("asks");
    assert_eq!((calls, samples, prompts.len()), (4, 2, 2));
}

#[test]
fn the_prompt_shows_what_the_rubric_and_mode_read_and_the_entry_criteria() {
    let needs = [RubricInput::Question, RubricInput::Answer, RubricInput::Contexts];
    let grounded = rubric(RubricOutput::PassFail, &needs);
    let keys = json!({"question": "How long?", "contexts": ["14 days.", "Cards."], "criteria": "Names the card.",
        "mode": "reference", "reference": "14 days."});
    let (_, _, prompts) = asked(&grounded, &keys).expect("asks");
    let (system, user) =
        (prompts[0]["system"].as_str().unwrap_or_default(), prompts[0]["user"].as_str().unwrap_or_default());
    assert!(system.contains("Fail when it is curt.\nNames the card.\n"), "{system}");
    for shown in ["How long?", "14 days.", "Cards.", "Refunds take 30 days."] {
        assert!(user.contains(shown), "{shown} in {user}");
    }
    assert!(user.contains("<reference-"), "reference mode shows the reference");
    let (_, _, plain) = asked(&pass_fail(), &json!({"question": "Unread?"})).expect("asks");
    assert!(!plain[0]["user"].as_str().unwrap_or_default().contains("Unread?"), "a key the rubric does not read");
}

#[test]
fn an_entry_missing_what_its_rubric_or_mode_needs_is_not_asked() {
    let needs_question = rubric(RubricOutput::PassFail, &[RubricInput::Question, RubricInput::Answer]);
    assert_eq!(asked(&needs_question, &json!({})), Err("`question` is missing".to_owned()));
    let needs_contexts = rubric(RubricOutput::PassFail, &[RubricInput::Answer, RubricInput::Contexts]);
    assert_eq!(asked(&needs_contexts, &json!({})), Err("`contexts` is missing".to_owned()));
    assert_eq!(asked(&pass_fail(), &json!({"mode": "reference"})), Err("`reference` is missing".to_owned()));
    assert_eq!(asked(&pass_fail(), &json!({"mode": "pairwise"})), Err("`against` is missing".to_owned()));
}

#[test]
fn a_bad_mode_criteria_samples_rubric_or_answer_is_not_asked() {
    assert_eq!(
        asked(&pass_fail(), &json!({"mode": "double"})),
        Err("`mode` is `double`; it takes single, reference, pairwise".to_owned())
    );
    assert_eq!(asked(&pass_fail(), &json!({"criteria": ["a"]})), Err("`criteria` is not text".to_owned()));
    for samples in [json!(0), json!(33), json!(2.5)] {
        let error = asked(&pass_fail(), &json!({"samples": samples})).expect_err("out of range");
        assert!(error.ends_with("it takes a whole number from 1 to 32"), "{error}");
    }
    let config = Map::new();
    let no_rubric = RubricJudge.ask(&ModelInput::new(&json!("x"), &config, None));
    assert_eq!(no_rubric, Err("the judge score names no rubric".to_owned()));
    let list = RubricJudge.ask(&ModelInput::new(&json!(["x"]), &config, Some(&pass_fail())));
    assert_eq!(list, Err("`of` is a list; a text scorer reads text".to_owned()));
}

#[test]
fn one_sample_scores_its_verdict_with_the_critique_as_the_reason() {
    let Scored::Value { score, reason, raw } =
        read(&pass_fail(), &json!({}), &["Critique: Says 30, not 14.\nVerdict: fail"])
    else {
        panic!("expected a score");
    };
    assert_eq!((score, reason.as_str()), (0.0, "fail: Says 30, not 14."));
    let judge = &raw["judge"];
    assert_eq!(
        (&judge["rubric"], &judge["promptVersion"], &judge["mode"], &judge["output"]),
        (&json!("supportTone"), &json!(1), &json!("single"), &json!("passFail"))
    );
    assert_eq!(judge["rubricHash"], json!(rubric_hash(&pass_fail())));
    let samples = json!([{"verdict": "fail", "score": 0.0, "critique": "Says 30, not 14.", "note": null}]);
    assert_eq!(judge["samples"], samples);
}

#[test]
fn samples_score_the_mean_of_the_decided_ones() {
    let scale = rubric(RubricOutput::Scale { min: 1, max: 5 }, &[RubricInput::Answer]);
    let texts = ["Good.\nVerdict: 5", "No verdict.", "Fair.\nVerdict: 3"];
    let Scored::Value { score, reason, raw } = read(&scale, &json!({"samples": 3}), &texts) else {
        panic!("expected a score");
    };
    assert!((score - 0.75).abs() < 1e-9, "{score}");
    assert_eq!(reason, "5: Good. (mean 0.75 of 2 decided samples of 3)");
    assert_eq!(raw["judge"]["samples"].as_array().map(Vec::len), Some(3));
}

#[test]
fn no_decided_sample_is_unknown_never_zero() {
    let scored = read(&pass_fail(), &json!({"samples": 2}), &["Cannot tell.\nVerdict: unknown", "Hmm."]);
    let Scored::Unknown { reason, raw } = scored else { panic!("expected unknown, got {scored:?}") };
    assert_eq!(reason, "unknown: the judge answered `unknown`");
    assert_eq!(raw["judge"]["samples"][1]["note"], json!("the judge's answer has no `Verdict:` line"));
}

#[test]
fn pairwise_reads_each_sample_as_both_orders() {
    let keys = json!({"mode": "pairwise", "question": "How long?", "against": "14 days."});
    let won = read(&preference(), &keys, &["Ours is right.\nVerdict: a", "Ours, as B.\nVerdict: b"]);
    assert!(
        matches!(&won, Scored::Value { score, reason, .. } if (*score - 1.0).abs() < f64::EPSILON && reason == "win: Ours is right.")
    );
    let biased = read(&preference(), &keys, &["First is better.\nVerdict: a", "First is better.\nVerdict: a"]);
    let Scored::Value { score, reason, .. } = biased else { panic!("expected a score") };
    assert_eq!((score, reason.as_str()), (0.5, "tie: preferred as A, not as B (position bias)"));
}

#[test]
fn answers_that_do_not_match_the_calls_are_an_error() {
    let scored = read(&pass_fail(), &json!({"samples": 2}), &["Verdict: pass"]);
    assert_eq!(scored, Scored::Error("expected 2 answers from the judge, got 1".to_owned()));
}

#[test]
fn the_default_threshold_is_the_outputs_and_1_in_pairwise() {
    let threshold = |rubric: Option<&Rubric>, keys: &Value| {
        let config = config(keys);
        RubricJudge.default_threshold(&ModelInput::new(&json!("x"), &config, rubric))
    };
    let scale = rubric(RubricOutput::Scale { min: 1, max: 5 }, &[RubricInput::Answer]);
    assert!((threshold(Some(&scale), &json!({})) - 0.75).abs() < f64::EPSILON);
    assert!((threshold(Some(&pass_fail()), &json!({})) - 1.0).abs() < f64::EPSILON);
    let pairwise = json!({"mode": "pairwise", "question": "q", "against": "y"});
    assert!((threshold(Some(&preference()), &pairwise) - 1.0).abs() < f64::EPSILON);
    assert!((threshold(None, &json!({})) - 1.0).abs() < f64::EPSILON);
}

#[test]
fn the_rubric_hash_names_the_rubric_and_prompt_version_in_12_hex() {
    let hash = rubric_hash(&pass_fail());
    assert!(hash.starts_with("b3:") && hash.len() == 15, "{hash}");
    assert_eq!(hash, rubric_hash(&pass_fail()));
    let mut changed = pass_fail();
    changed.criteria.push_str("Also kind.");
    assert_ne!(hash, rubric_hash(&changed));
}

fn tokens(texts: &[&str], top: &[(&str, f64)]) -> Vec<crate::TokenLogprob> {
    let last = texts.len().saturating_sub(1);
    let top: Vec<(String, f64)> = top.iter().map(|(token, p)| ((*token).to_owned(), p.ln())).collect();
    let token = |(at, text): (usize, &&str)| crate::TokenLogprob {
        token: (*text).to_owned(),
        logprob: 0.0,
        top: if at == last { top.clone() } else { Vec::new() },
    };
    texts.iter().enumerate().map(token).collect()
}

fn weighed(keys: &Value, answer: AiAnswer) -> Scored {
    let scale = rubric(RubricOutput::Scale { min: 1, max: 5 }, &[RubricInput::Answer]);
    let config = config(keys);
    RubricJudge.read(&ModelInput::new(&json!("Refunds take 30 days."), &config, Some(&scale)), &[answer])
}

#[test]
fn logprobs_weigh_the_verdict_over_the_scale_and_say_so_in_raw() {
    let text = ["Clear.\n", "Verdict", ":", " 4"];
    let logprobs = tokens(&text, &[(" 4", 0.6), (" 3", 0.2), (" 5", 0.2)]);
    let answer = AiAnswer { text: text.concat(), logprobs: Some(logprobs), ..AiAnswer::default() };
    let Scored::Value { score, raw, .. } = weighed(&json!({"logprobs": true}), answer.clone()) else {
        panic!("a score")
    };
    assert!((score - 0.75).abs() < 1e-9, "{score}");
    assert_eq!(raw["judge"]["logprobs"], json!("weighted"));
    let Scored::Value { raw, .. } = weighed(&json!({}), answer) else { panic!("a score") };
    assert!(raw["judge"].get("logprobs").is_none(), "only when asked");
}

#[test]
fn an_answer_without_usable_logprobs_is_read_from_its_text() {
    let plain = AiAnswer { text: "Fine.\nVerdict: 5".to_owned(), ..AiAnswer::default() };
    let Scored::Value { score, raw, .. } = weighed(&json!({"logprobs": "true"}), plain) else { panic!("a score") };
    assert_eq!((score, &raw["judge"]["logprobs"]), (1.0, &json!("missing")));
    let split = tokens(&["Fine.\n", "Verdict:", " ", "five"], &[]);
    let odd = AiAnswer { text: "Fine.\nVerdict: 5".to_owned(), logprobs: Some(split), ..AiAnswer::default() };
    let Scored::Value { score, raw, .. } = weighed(&json!({"logprobs": true}), odd) else { panic!("a score") };
    assert_eq!((score, &raw["judge"]["logprobs"]), (1.0, &json!("text")));
}

#[test]
fn a_scale_verdict_split_over_digit_tokens_is_read_from_its_text() {
    let scale = rubric(RubricOutput::Scale { min: 1, max: 10 }, &[RubricInput::Answer]);
    let token = |text: &str, top: &[(&str, f64)]| crate::TokenLogprob {
        token: text.to_owned(),
        logprob: 0.0,
        top: top.iter().map(|(token, p)| ((*token).to_owned(), p.ln())).collect(),
    };
    let logprobs = vec![
        token("Verdict", &[]),
        token(":", &[]),
        token(" ", &[]),
        token("1", &[("1", 0.9), ("9", 0.1)]),
        token("0", &[]),
    ];
    let answer = AiAnswer { text: "Verdict: 10".to_owned(), logprobs: Some(logprobs), ..AiAnswer::default() };
    let config = config(&json!({"logprobs": true}));
    let read = RubricJudge.read(&ModelInput::new(&json!("x"), &config, Some(&scale)), &[answer]);
    let Scored::Value { score, raw, .. } = read else { panic!("a score") };
    assert_eq!((score, &raw["judge"]["logprobs"]), (1.0, &json!("text")), "`1` of `10` is not weighed");
}
