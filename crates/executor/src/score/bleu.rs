//! Sentence BLEU-4 as sacreBLEU's `sentence_bleu` gives it with `exp` smoothing (D1200): clipped
//! n-gram precisions up to the longest order the answer has, their geometric mean, and the
//! brevity penalty.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::similarity::Measured;
use super::text;

/// The longest n-gram counted.
const ORDER: usize = 4;

/// BLEU of `answer` against `reference`, from 0 to 1; 0 when no word of the answer is in it.
///
/// # Errors
///
/// When either side is over the caps.
pub fn sentence(answer: &str, reference: &str) -> Result<Measured, String> {
    let (answer, reference) = (text::tokens(answer)?, text::tokens(reference)?);
    let precisions = smoothed(&answer, &reference);
    let penalty = brevity(answer.len(), reference.len());
    let score = if matches(&answer, &reference, 1) == 0 { 0.0 } else { penalty * geometric_mean(&precisions) };
    let mut raw = Map::new();
    let _: Option<Value> = raw.insert("precisions".to_owned(), json!(precisions));
    let _: Option<Value> = raw.insert("brevityPenalty".to_owned(), json!(penalty));
    Ok((score, raw))
}

/// The precision of each order the answer has: matches over n-grams, and where nothing matches,
/// 1 over the n-grams times 2, 4, 8… for each order so far that matched nothing.
fn smoothed(answer: &[String], reference: &[String]) -> Vec<f64> {
    let mut precisions = Vec::with_capacity(ORDER);
    let mut halving = 1;
    for n in 1..=ORDER.min(answer.len()) {
        let total = answer.len() + 1 - n;
        let matched = matches(answer, reference, n);
        if matched == 0 {
            halving *= 2;
            precisions.push(text::ratio(1, halving * total));
        } else {
            precisions.push(text::ratio(matched, total));
        }
    }
    precisions
}

/// The answer's `n`-grams found in the reference, each counted at most as often as it is there.
fn matches(answer: &[String], reference: &[String], n: usize) -> usize {
    let wanted = counts(reference, n);
    counts(answer, n).iter().map(|(gram, count)| (*count).min(wanted.get(gram).copied().unwrap_or(0))).sum()
}

fn counts(tokens: &[String], n: usize) -> BTreeMap<&[String], usize> {
    let mut counts = BTreeMap::new();
    for gram in tokens.windows(n) {
        *counts.entry(gram).or_insert(0) += 1;
    }
    counts
}

/// 1 when the answer is as long as the reference, less the shorter it is; 0 for no answer.
fn brevity(answer: usize, reference: usize) -> f64 {
    match answer {
        0 => 0.0,
        _ if answer >= reference => 1.0,
        _ => (1.0 - text::ratio(reference, answer)).exp(),
    }
}

fn geometric_mean(precisions: &[f64]) -> f64 {
    let logs: f64 = precisions.iter().map(|precision| precision.ln()).sum();
    (logs / text::ratio(precisions.len(), 1)).exp()
}

#[cfg(test)]
#[path = "bleu_tests.rs"]
mod tests;
