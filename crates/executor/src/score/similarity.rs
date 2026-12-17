//! `similarity` (D1200): how close the answer is to a reference, or to the best of several, by
//! ROUGE-L, sentence BLEU or a fuzzy ratio of characters.

use serde_json::{Map, Value, json};

use super::{ScoreInput, Scored, Scorer, bleu, read, text};

/// One metric's score of an answer against one reference, with its detail.
pub type Measured = (f64, Map<String, Value>);

/// How a metric scores an answer against one reference.
type Measure = fn(&str, &str) -> Result<Measured, String>;

/// Each `metric` by name, with its default threshold.
const METRICS: [(&str, Measure, f64); 3] =
    [("rougeL", rouge_l, 0.75), ("bleu", bleu::sentence, 0.5), ("fuzzy", fuzzy, 0.8)];

/// The `similarity` scorer.
#[derive(Debug)]
pub struct Similarity;

impl Scorer for Similarity {
    fn default_threshold(&self, config: &Map<String, Value>) -> f64 {
        metric(config).map_or(1.0, |(_, _, threshold)| threshold)
    }

    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let answer = read::text(input.of)?;
    let references = read::texts(input.config, "value")?;
    let (name, measure, _) = metric(input.config)?;
    let mut best: Option<(usize, Measured)> = None;
    for (at, reference) in references.iter().enumerate() {
        let measured = measure(&answer, reference)?;
        if best.as_ref().is_none_or(|(_, (score, _))| measured.0 > *score) {
            best = Some((at, measured));
        }
    }
    let Some((at, (score, mut raw))) = best else { return Err("`value` is an empty list".to_owned()) };
    let against = if references.len() == 1 { "the reference".to_owned() } else { format!("reference {}", at + 1) };
    let reason = format!("the answer's {name} against {against} is {score:.2}");
    let _: Option<Value> = raw.insert("metric".to_owned(), json!(name));
    let _: Option<Value> = raw.insert("reference".to_owned(), json!(at));
    Ok(Scored::Value { score, reason, raw: Value::Object(raw) })
}

/// The entry's `metric`, `rougeL` when it names none.
fn metric(config: &Map<String, Value>) -> Result<(&'static str, Measure, f64), String> {
    let word = read::word(config, "metric", "rougeL")?;
    METRICS.into_iter().find(|(name, _, _)| *name == word).ok_or_else(|| {
        let names: Vec<&str> = METRICS.iter().map(|(name, _, _)| *name).collect();
        format!("`metric` is `{word}`; it takes {}", names.join(", "))
    })
}

/// ROUGE-L: the F1 of the longest common subsequence of tokens, as `rouge-score` gives it.
fn rouge_l(answer: &str, reference: &str) -> Result<Measured, String> {
    let (answer, reference) = (text::tokens(answer)?, text::tokens(reference)?);
    let common = text::lcs_len(&answer, &reference);
    let (precision, recall) = (text::ratio(common, answer.len()), text::ratio(common, reference.len()));
    let score = if common == 0 { 0.0 } else { 2.0 * precision * recall / (precision + recall) };
    let mut raw = Map::new();
    let _: Option<Value> = raw.insert("precision".to_owned(), json!(precision));
    let _: Option<Value> = raw.insert("recall".to_owned(), json!(recall));
    Ok((score, raw))
}

/// rapidfuzz's `ratio` on lowercased text: twice the longest common subsequence of characters
/// over both lengths; two empty texts are the same.
fn fuzzy(answer: &str, reference: &str) -> Result<Measured, String> {
    let (answer, reference) = (text::characters(answer)?, text::characters(reference)?);
    let total = answer.len() + reference.len();
    let score = if total == 0 { 1.0 } else { text::ratio(2 * text::lcs_len(&answer, &reference), total) };
    Ok((score, Map::new()))
}

#[cfg(test)]
#[path = "similarity_tests.rs"]
mod tests;
