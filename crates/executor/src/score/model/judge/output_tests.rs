use vc_model::{RubricLabel, RubricOutput};

use super::{CRITIQUE_CHARS, Graded, Outcome, cut, graded, reading, verdict};

fn labels() -> RubricOutput {
    let label = |word: &str, score: f64| RubricLabel { word: word.to_owned(), score };
    RubricOutput::Labels { labels: vec![label("correct", 1.0), label("partial", 0.5), label("incorrect", 0.0)] }
}

fn decided(word: &str, score: f64) -> Outcome {
    Outcome::Decided { word: word.to_owned(), score, stated: score }
}

#[test]
fn each_output_lists_its_words_with_their_scores_and_default_threshold() {
    let pass_fail = reading(&RubricOutput::PassFail);
    assert_eq!((pass_fail.kind(), pass_fail.contract()), ("passFail", "`pass` or `fail`".to_owned()));
    assert_eq!(pass_fail.words(), [("pass".to_owned(), 1.0), ("fail".to_owned(), 0.0)]);
    assert!((pass_fail.default_threshold() - 1.0).abs() < f64::EPSILON);
    let labels = reading(&labels());
    assert_eq!((labels.kind(), labels.contract()), ("labels", "one of `correct`, `partial`, `incorrect`".to_owned()));
    assert!((labels.default_threshold() - 1.0).abs() < f64::EPSILON, "the best label's score");
    let scale = reading(&RubricOutput::Scale { min: 1, max: 5 });
    assert_eq!((scale.kind(), scale.contract()), ("scale", "a whole number from 1 to 5".to_owned()));
    let words: Vec<(&str, f64)> = scale.words().iter().map(|(word, score)| (word.as_str(), *score)).collect();
    assert_eq!(words, [("1", 0.0), ("2", 0.25), ("3", 0.5), ("4", 0.75), ("5", 1.0)]);
    assert!((scale.default_threshold() - 0.75).abs() < f64::EPSILON, "4 of 5");
}

#[test]
fn a_labels_default_threshold_is_its_best_word_and_a_backwards_scale_has_no_words() {
    let label = |word: &str, score: f64| RubricLabel { word: word.to_owned(), score };
    let capped = RubricOutput::Labels { labels: vec![label("good", 0.8), label("bad", 0.0)] };
    assert!((reading(&capped).default_threshold() - 0.8).abs() < f64::EPSILON);
    assert_eq!(reading(&RubricOutput::Scale { min: 3, max: 3 }).words().len(), 0);
}

#[test]
fn the_verdict_is_the_word_on_the_last_verdict_line_without_case_markdown_or_quotes() {
    assert_eq!(verdict("Verdict: pass"), Some("pass".to_owned()));
    assert_eq!(verdict("**Verdict:** FAIL."), Some("fail".to_owned()));
    assert_eq!(verdict("verdict: `partial`"), Some("partial".to_owned()));
    assert_eq!(verdict("> ## Verdict: \"4\""), Some("4".to_owned()));
    assert_eq!(verdict("- _Verdict_: tie"), Some("tie".to_owned()));
    assert_eq!(verdict("Verdict:"), None);
    assert_eq!(verdict("The verdict: pass"), None, "only a line that starts with it");
    assert_eq!(verdict("I think it passes."), None);
}

#[test]
fn an_answer_reads_as_the_critique_then_the_last_verdict() {
    let reading = reading(&RubricOutput::PassFail);
    let text = "Critique: The answer says 30 days; the context says 14.\nVerdict: pass\nOn reflection:\nVerdict: fail";
    let read = graded(&*reading, text);
    assert_eq!(read.outcome, decided("fail", 0.0));
    assert_eq!(read.critique, "The answer says 30 days; the context says 14.\nVerdict: pass\nOn reflection:");
    let scale = reading_scale();
    assert_eq!(graded(&*scale, "Clear and direct.\n\nVerdict: 4").outcome, decided("4", 0.75));
}

fn reading_scale() -> Box<dyn super::Reading> {
    reading(&RubricOutput::Scale { min: 1, max: 5 })
}

#[test]
fn a_missing_line_a_foreign_word_a_number_off_the_scale_and_unknown_are_undecided() {
    let undecided = |reading: &dyn super::Reading, text: &str| match graded(reading, text) {
        Graded { outcome: Outcome::Undecided(why), .. } => why,
        other => panic!("expected undecided, got {other:?}"),
    };
    let pass_fail = reading(&RubricOutput::PassFail);
    assert_eq!(undecided(&*pass_fail, "I think it is fine."), "the judge's answer has no `Verdict:` line");
    assert_eq!(undecided(&*pass_fail, "Verdict: maybe"), "the judge's verdict `maybe` is not `pass` or `fail`");
    assert_eq!(undecided(&*pass_fail, "Hard to say.\nVerdict: unknown"), "the judge answered `unknown`");
    let scale = reading_scale();
    assert_eq!(undecided(&*scale, "Verdict: 7"), "the judge's verdict `7` is not a whole number from 1 to 5");
    assert_eq!(undecided(&*scale, "Verdict: 4.5"), "the judge's verdict `4.5` is not a whole number from 1 to 5");
    assert_eq!(graded(&*pass_fail, "No verdict here.").critique, "No verdict here.");
}

#[test]
fn a_critique_is_cut_to_1000_characters() {
    let long = "é".repeat(CRITIQUE_CHARS + 5);
    let kept = cut(&long);
    assert_eq!(kept.chars().count(), CRITIQUE_CHARS + 1);
    assert!(kept.ends_with('…'));
    assert_eq!(cut("short"), "short");
    let read = graded(&*reading(&RubricOutput::PassFail), &format!("{long}\nVerdict: pass"));
    assert_eq!(read.critique.chars().count(), CRITIQUE_CHARS + 1);
}
