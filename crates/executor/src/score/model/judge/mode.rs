//! A judge's `mode` (D1240): each is a [`Mode`], which says what the judge is asked, which answers
//! each call shows, and how one sample's verdicts make its score.

use serde_json::{Value, json};
use vc_model::JudgeMode;

use super::output::{Graded, Outcome};

/// The answers one call shows, each by its tag name: `answer`, or `answer-a` and `answer-b`.
pub type Shown = Vec<(&'static str, String)>;

/// One judge mode.
pub trait Mode: Send + Sync {
    /// The mode it is.
    fn mode(&self) -> JudgeMode;
    /// The entry key the mode needs besides the rubric's inputs: `reference` or `against`.
    fn needs(&self) -> Option<&'static str>;
    /// What the judge grades, after "You are grading ".
    fn task(&self) -> &'static str;
    /// The answers each call shows, given the answer scored and the entry's `against`.
    fn calls(&self, answer: &str, against: Option<&str>) -> Vec<Shown>;
    /// One sample's score from its calls' answers, read in the order [`Mode::calls`] gives.
    fn combine(&self, graded: &[Graded]) -> Sample;
}

/// One sample: what its calls made of the answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    /// The verdict word; `None` when the sample is undecided.
    pub verdict: Option<String>,
    /// Its score; `None` when undecided.
    pub score: Option<f64>,
    /// The first call's critique.
    pub critique: String,
    /// Why it is undecided, or a tie's cause; `None` otherwise.
    pub note: Option<String>,
}

impl Sample {
    /// The sample as `raw.judge.samples` lists it.
    pub fn to_json(&self) -> Value {
        json!({"verdict": self.verdict, "score": self.score, "critique": self.critique, "note": self.note})
    }

    /// The sample's line for a reason: `fail: <critique>`, or `tie: <note>`.
    pub fn line(&self) -> String {
        let word = self.verdict.as_deref().unwrap_or("unknown");
        let why = self.note.as_deref().unwrap_or(&self.critique);
        if why.is_empty() { word.to_owned() } else { format!("{word}: {why}") }
    }
}

/// A mode that shows the answer once: `single` and `reference`, which differ only in what they
/// need and say.
struct Alone {
    mode: JudgeMode,
    needs: Option<&'static str>,
    task: &'static str,
}

/// `single`: the answer alone, against the rubric.
const SINGLE: Alone = Alone { mode: JudgeMode::Single, needs: None, task: "an answer against a rubric" };

/// `reference`: the answer against the entry's `reference`, which is known to be right.
const REFERENCE: Alone = Alone {
    mode: JudgeMode::Reference,
    needs: Some("reference"),
    task: "an answer against a reference answer that is known to be right, and a rubric",
};

impl Mode for Alone {
    fn mode(&self) -> JudgeMode {
        self.mode
    }

    fn needs(&self) -> Option<&'static str> {
        self.needs
    }

    fn task(&self) -> &'static str {
        self.task
    }

    fn calls(&self, answer: &str, _against: Option<&str>) -> Vec<Shown> {
        vec![vec![("answer", answer.to_owned())]]
    }

    fn combine(&self, graded: &[Graded]) -> Sample {
        let Some(only) = graded.first() else { return undecided(String::new(), "the sample has no answer") };
        match &only.outcome {
            Outcome::Decided { word, score, .. } => {
                Sample { verdict: Some(word.clone()), score: Some(*score), critique: only.critique.clone(), note: None }
            }
            Outcome::Undecided(why) => undecided(only.critique.clone(), why),
        }
    }
}

/// `pairwise`: the answer against `against`, asked in both orders.
struct Pairwise;

impl Mode for Pairwise {
    fn mode(&self) -> JudgeMode {
        JudgeMode::Pairwise
    }

    fn needs(&self) -> Option<&'static str> {
        Some("against")
    }

    fn task(&self) -> &'static str {
        "two answers to the same question, answer A and answer B, against a rubric"
    }

    fn calls(&self, answer: &str, against: Option<&str>) -> Vec<Shown> {
        let (answer, against) = (answer.to_owned(), against.unwrap_or_default().to_owned());
        vec![
            vec![("answer-a", answer.clone()), ("answer-b", against.clone())],
            vec![("answer-a", against), ("answer-b", answer)],
        ]
    }

    fn combine(&self, graded: &[Graded]) -> Sample {
        let critique = graded.first().map(|first| first.critique.clone()).unwrap_or_default();
        let [first, second] = graded else { return undecided(critique, "a pairwise sample takes two answers") };
        match (&first.outcome, &second.outcome) {
            (Outcome::Decided { score: a, stated: said_a, .. }, Outcome::Decided { score: b, stated: said_b, .. }) => {
                both_orders((*said_a, 1.0 - said_b), f64::midpoint(*a, 1.0 - b), &critique)
            }
            (Outcome::Undecided(why), _) | (_, Outcome::Undecided(why)) => undecided(critique, why),
        }
    }
}

/// Every mode, by the [`JudgeMode`] it is.
const MODES: [&dyn Mode; 3] = [&SINGLE, &REFERENCE, &Pairwise];

/// The strategy for `mode`.
pub fn mode(mode: JudgeMode) -> &'static dyn Mode {
    MODES.into_iter().find(|strategy| strategy.mode() == mode).unwrap_or(&SINGLE)
}

/// A pairwise sample from the answer's word scores shown as A and shown as B (D1240): the same
/// in both orders stands, scored `mean`, the two orders' scores averaged (D1503); orders whose
/// words disagree are a tie, 0.5, from position bias.
fn both_orders((as_a, as_b): (f64, f64), mean: f64, critique: &str) -> Sample {
    let decided = |word: &str, score: f64, note: Option<String>| Sample {
        verdict: Some(word.to_owned()),
        score: Some(score),
        critique: critique.to_owned(),
        note,
    };
    if (as_a - as_b).abs() > f64::EPSILON {
        let (won, lost) = if as_a > as_b { ("A", "B") } else { ("B", "A") };
        return decided("tie", 0.5, Some(format!("preferred as {won}, not as {lost} (position bias)")));
    }
    match as_a {
        won if won >= 1.0 => decided("win", mean, None),
        lost if lost <= 0.0 => decided("loss", mean, None),
        _ => decided("tie", mean, Some("judged a tie".to_owned())),
    }
}

/// An undecided sample, and why.
fn undecided(critique: String, why: &str) -> Sample {
    Sample { verdict: None, score: None, critique, note: Some(why.to_owned()) }
}

#[cfg(test)]
#[path = "mode_tests.rs"]
mod tests;
