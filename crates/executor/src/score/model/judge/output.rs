//! How a judge's answer is read (D1239): each rubric output is a [`Reading`], a table of the words
//! the judge may give and the score of each, and every answer is read the same way: the critique,
//! then the word on its last `Verdict:` line, looked up in that table.

use vc_model::RubricOutput;

use crate::AiAnswer;
use crate::ai::weighted;

/// The word a judge gives when the inputs do not let it decide (D1238); always allowed.
pub const UNKNOWN: &str = "unknown";

/// The most characters of a critique kept (D1249).
pub const CRITIQUE_CHARS: usize = 1000;

/// One rubric output kind: the words its judge may give, each with its score.
pub trait Reading: Send + Sync {
    /// The kind as a rubric writes it: `passFail`, `labels` or `scale`.
    fn kind(&self) -> &'static str;
    /// The words, each with its score from 0 to 1, in the order the prompt lists them.
    fn words(&self) -> &[(String, f64)];
    /// What the prompt asks for in place of `<word>`: `` `pass` or `fail` ``.
    fn contract(&self) -> String;
    /// The threshold when the entry writes none: the best word's score.
    fn default_threshold(&self) -> f64 {
        self.words().iter().map(|(_, score)| *score).fold(0.0, f64::max)
    }
}

/// `pass` 1 and `fail` 0.
struct PassFail {
    words: Vec<(String, f64)>,
}

impl Reading for PassFail {
    fn kind(&self) -> &'static str {
        "passFail"
    }

    fn words(&self) -> &[(String, f64)] {
        &self.words
    }

    fn contract(&self) -> String {
        "`pass` or `fail`".to_owned()
    }
}

/// A rubric's own words and scores.
struct Labels {
    words: Vec<(String, f64)>,
}

impl Reading for Labels {
    fn kind(&self) -> &'static str {
        "labels"
    }

    fn words(&self) -> &[(String, f64)] {
        &self.words
    }

    fn contract(&self) -> String {
        let quoted: Vec<String> = self.words.iter().map(|(word, _)| format!("`{word}`")).collect();
        format!("one of {}", quoted.join(", "))
    }
}

/// A whole number from `min` to `max`, scored `(n - min) / (max - min)`.
struct Scale {
    min: i64,
    max: i64,
    words: Vec<(String, f64)>,
}

/// How far up a scale its default threshold sits: 4 of 1 to 5 (D1239).
const SCALE_THRESHOLD: f64 = 0.75;

impl Reading for Scale {
    fn kind(&self) -> &'static str {
        "scale"
    }

    fn words(&self) -> &[(String, f64)] {
        &self.words
    }

    fn contract(&self) -> String {
        format!("a whole number from {} to {}", self.min, self.max)
    }

    fn default_threshold(&self) -> f64 {
        SCALE_THRESHOLD
    }
}

/// The reading of `output`.
pub fn reading(output: &RubricOutput) -> Box<dyn Reading> {
    match output {
        RubricOutput::PassFail => {
            Box::new(PassFail { words: vec![("pass".to_owned(), 1.0), ("fail".to_owned(), 0.0)] })
        }
        RubricOutput::Labels { labels } => {
            Box::new(Labels { words: labels.iter().map(|label| (label.word.clone(), label.score)).collect() })
        }
        RubricOutput::Scale { min, max } => Box::new(Scale { min: *min, max: *max, words: steps(*min, *max) }),
    }
}

/// Each whole number of a scale with its score; an empty table for a scale that is not one.
fn steps(min: i64, max: i64) -> Vec<(String, f64)> {
    let span = max.saturating_sub(min);
    if span <= 0 {
        return Vec::new();
    }
    (0..=span).map(|step| (min.saturating_add(step).to_string(), ratio(step, span))).collect()
}

/// `step / span`, both small whole numbers (a scale has at most 11 steps).
#[expect(clippy::cast_precision_loss, reason = "a scale's steps are at most 11, far inside f64's exact range")]
fn ratio(step: i64, span: i64) -> f64 {
    step as f64 / span as f64
}

/// What one answer says.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// One of the output's words, with its score.
    Decided {
        /// The word.
        word: String,
        /// Its score: the word's own, or under `logprobs: true` G-Eval's weighting.
        score: f64,
        /// The word's own score, whatever the weighting, so pairwise orders agree by their words.
        stated: f64,
    },
    /// No verdict: the judge answered `unknown`, gave no `Verdict:` line, or a foreign word.
    Undecided(String),
}

/// One answer read: what it says and the critique before its verdict.
#[derive(Clone, Debug, PartialEq)]
pub struct Graded {
    /// The verdict.
    pub outcome: Outcome,
    /// The critique, cut to [`CRITIQUE_CHARS`].
    pub critique: String,
}

/// `text` read against `reading`: the word on its last `Verdict:` line, and what comes before.
pub fn graded(reading: &dyn Reading, text: &str) -> Graded {
    let lines: Vec<&str> = text.lines().collect();
    let Some(at) = lines.iter().rposition(|line| verdict(line).is_some()) else {
        let critique = cut(text.trim());
        return Graded {
            outcome: Outcome::Undecided("the judge's answer has no `Verdict:` line".to_owned()),
            critique,
        };
    };
    let word = verdict(lines[at]).unwrap_or_default();
    let critique = cut(lines[..at].join("\n").trim().trim_start_matches("Critique:").trim());
    Graded { outcome: outcome(reading, &word), critique }
}

/// How an answer was scored under `logprobs: true` (D1242), from best to worst: a score's
/// answers report the worst of theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weighing {
    /// G-Eval's weighting of the verdict token's top logprobs.
    Weighted,
    /// The answer had logprobs, but none at a whole verdict word: read from the text.
    Text,
    /// The answer had no logprobs: read from the text, with V5149.
    Missing,
}

impl Weighing {
    /// The word `raw.judge.logprobs` gives it.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Weighted => "weighted",
            Self::Text => "text",
            Self::Missing => "missing",
        }
    }
}

/// `answer` read against `reading` with its logprobs weighed: a decided verdict's score becomes
/// G-Eval's weighted score when the logprobs allow it.
pub fn weighed(reading: &dyn Reading, answer: &AiAnswer) -> (Graded, Weighing) {
    let mut graded = graded(reading, &answer.text);
    let Some(logprobs) = &answer.logprobs else { return (graded, Weighing::Missing) };
    let Outcome::Decided { word, score, .. } = &mut graded.outcome else { return (graded, Weighing::Text) };
    match weighted(logprobs, reading.words(), word) {
        Some(weighed) => {
            *score = weighed;
            (graded, Weighing::Weighted)
        }
        None => (graded, Weighing::Text),
    }
}

/// `word` looked up in the reading's table; `unknown` and a foreign word are undecided.
fn outcome(reading: &dyn Reading, word: &str) -> Outcome {
    if word == UNKNOWN {
        return Outcome::Undecided("the judge answered `unknown`".to_owned());
    }
    let found = reading.words().iter().find(|(known, _)| known == word);
    found.map_or_else(
        || Outcome::Undecided(format!("the judge's verdict `{word}` is not {}", reading.contract())),
        |(word, score)| Outcome::Decided { word: word.clone(), score: *score, stated: *score },
    )
}

/// The word of a `Verdict: <word>` line, lower-cased, without Markdown emphasis, quotes or a
/// closing full stop; `None` for any other line.
pub fn verdict(line: &str) -> Option<String> {
    let plain: String = line.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '"' | '\'')).collect();
    let plain = plain.trim().trim_start_matches(['#', '>', '-', ' ']).to_lowercase();
    let word = plain.strip_prefix("verdict:")?.trim().trim_end_matches('.').trim();
    (!word.is_empty()).then(|| word.to_owned())
}

/// `text` cut to [`CRITIQUE_CHARS`] characters, with `…` when cut.
pub fn cut(text: &str) -> String {
    match text.char_indices().nth(CRITIQUE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
