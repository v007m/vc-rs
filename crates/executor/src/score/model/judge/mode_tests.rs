use vc_model::JudgeMode;

use super::super::output::{Graded, Outcome};
use super::{Sample, mode};

fn said(word: &str, score: f64) -> Graded {
    weighed(word, score, score)
}

/// A verdict whose word scores `stated`, weighed by its logprobs to `score`.
fn weighed(word: &str, stated: f64, score: f64) -> Graded {
    Graded { outcome: Outcome::Decided { word: word.to_owned(), score, stated }, critique: format!("why {word}") }
}

fn undecided(why: &str) -> Graded {
    Graded { outcome: Outcome::Undecided(why.to_owned()), critique: "unsure".to_owned() }
}

/// A sample's verdict, score and note.
type Seen<'s> = (Option<&'s str>, Option<f64>, Option<&'s str>);

fn scored(sample: &Sample) -> Seen<'_> {
    (sample.verdict.as_deref(), sample.score, sample.note.as_deref())
}

#[test]
fn each_mode_is_found_by_its_judge_mode_with_what_it_needs() {
    for each in JudgeMode::ALL {
        assert_eq!(mode(each).mode(), each);
    }
    let needs = JudgeMode::ALL.map(|each| mode(each).needs());
    assert_eq!(needs, [None, Some("reference"), Some("against")]);
    assert!(mode(JudgeMode::Reference).task().contains("reference answer"));
}

#[test]
fn single_and_reference_show_the_answer_once_and_keep_its_verdict() {
    for each in [JudgeMode::Single, JudgeMode::Reference] {
        let strategy = mode(each);
        assert_eq!(strategy.calls("Paris", Some("ignored")), [vec![("answer", "Paris".to_owned())]]);
        let sample = strategy.combine(&[said("partial", 0.5)]);
        assert_eq!(scored(&sample), (Some("partial"), Some(0.5), None));
        assert_eq!(sample.line(), "partial: why partial");
        let none = strategy.combine(&[undecided("the judge answered `unknown`")]);
        assert_eq!(scored(&none), (None, None, Some("the judge answered `unknown`")));
        assert_eq!(none.line(), "unknown: the judge answered `unknown`");
    }
}

#[test]
fn pairwise_shows_the_answer_as_a_then_as_b() {
    let calls = mode(JudgeMode::Pairwise).calls("ours", Some("theirs"));
    let a_first = vec![("answer-a", "ours".to_owned()), ("answer-b", "theirs".to_owned())];
    let b_first = vec![("answer-a", "theirs".to_owned()), ("answer-b", "ours".to_owned())];
    assert_eq!(calls, [a_first, b_first]);
}

#[test]
fn pairwise_scores_a_win_in_both_orders_1_a_loss_0_and_anything_else_a_tie() {
    let pairwise = mode(JudgeMode::Pairwise);
    let combined = |first: Graded, second: Graded| pairwise.combine(&[first, second]);
    let won = combined(said("a", 1.0), said("b", 0.0));
    assert_eq!(scored(&won), (Some("win"), Some(1.0), None));
    assert_eq!(won.line(), "win: why a");
    assert_eq!(scored(&combined(said("b", 0.0), said("a", 1.0))), (Some("loss"), Some(0.0), None));
    let biased = combined(said("a", 1.0), said("a", 1.0));
    assert_eq!(scored(&biased), (Some("tie"), Some(0.5), Some("preferred as A, not as B (position bias)")));
    assert_eq!(biased.line(), "tie: preferred as A, not as B (position bias)");
    let other_way = combined(said("b", 0.0), said("b", 0.0));
    assert_eq!(other_way.note.as_deref(), Some("preferred as B, not as A (position bias)"));
    let tie = combined(said("tie", 0.5), said("tie", 0.5));
    assert_eq!(scored(&tie), (Some("tie"), Some(0.5), Some("judged a tie")));
}

#[test]
fn weighted_pairwise_orders_agree_by_their_words_and_average_their_scores() {
    let pairwise = mode(JudgeMode::Pairwise);
    let won = pairwise.combine(&[weighed("a", 1.0, 0.97), weighed("b", 0.0, 0.03)]);
    assert_eq!((won.verdict.as_deref(), won.note.as_deref()), (Some("win"), None));
    assert!(won.score.is_some_and(|score| (score - 0.97).abs() < 1e-9), "{won:?}");
    let surer_once = pairwise.combine(&[weighed("a", 1.0, 0.97), weighed("b", 0.0, 0.11)]);
    assert_eq!(surer_once.verdict.as_deref(), Some("win"), "both orders said the answer won");
    assert!(surer_once.score.is_some_and(|score| (score - 0.93).abs() < 1e-9), "{surer_once:?}");
    let lost = pairwise.combine(&[weighed("b", 0.0, 0.1), weighed("a", 1.0, 0.8)]);
    assert!(lost.verdict.as_deref() == Some("loss") && lost.score.is_some_and(|score| (score - 0.15).abs() < 1e-9));
    let biased = pairwise.combine(&[weighed("a", 1.0, 0.97), weighed("a", 1.0, 0.9)]);
    assert_eq!(scored(&biased), (Some("tie"), Some(0.5), Some("preferred as A, not as B (position bias)")));
}

#[test]
fn a_pairwise_sample_with_an_undecided_order_is_undecided() {
    let pairwise = mode(JudgeMode::Pairwise);
    let sample = pairwise.combine(&[said("a", 1.0), undecided("the judge's answer has no `Verdict:` line")]);
    assert_eq!(scored(&sample), (None, None, Some("the judge's answer has no `Verdict:` line")));
    assert_eq!(sample.critique, "why a");
    assert_eq!(pairwise.combine(&[said("a", 1.0)]).note.as_deref(), Some("a pairwise sample takes two answers"));
}

#[test]
fn a_sample_lists_its_verdict_score_critique_and_note() {
    let json = mode(JudgeMode::Single).combine(&[said("fail", 0.0)]).to_json();
    assert_eq!(json, serde_json::json!({"verdict": "fail", "score": 0.0, "critique": "why fail", "note": null}));
}
