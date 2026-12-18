//! `trajectory` (D1202): how a sequence of tool calls, often a whole agent run, compares with the
//! expected one, in agentevals' and Vertex's modes. Calls compare as `toolCalls`'s do.

use serde_json::json;

use super::calls::{self, Call};
use super::{ScoreInput, Scored, Scorer, read, text};

/// A mode's score of the sent calls against the expected ones, with how many were matched.
type Measure = fn(&[Call], &[Call]) -> (usize, f64);

/// Each `mode` by name; the first five score 1 or 0, the last two are graded.
const MODES: [(&str, Measure); 7] = [
    ("strict", strict),
    ("inOrder", in_order),
    ("unordered", unordered),
    ("subset", subset),
    ("superset", superset),
    ("precision", precision),
    ("recall", recall),
];

/// The `trajectory` scorer.
#[derive(Debug)]
pub struct Trajectory;

impl Scorer for Trajectory {
    fn score(&self, input: &ScoreInput<'_>) -> Scored {
        scored(input).unwrap_or_else(Scored::Error)
    }
}

fn scored(input: &ScoreInput<'_>) -> Result<Scored, String> {
    let expected = calls::expected(input.config)?;
    let sent = calls::sent(input.of, true)?;
    let (name, measure) = mode(input)?;
    let (matched, score) = measure(&expected, &sent);
    let (sent_len, expected_len) = (sent.len(), expected.len());
    let reason =
        format!("{matched} of {sent_len} call(s) matched {expected_len} expected, in mode `{name}`: {score:.2}");
    let raw = json!({ "matched": matched, "actual": names(&sent), "expected": names(&expected) });
    Ok(Scored::Value { score, reason, raw })
}

/// The entry's `mode`, `strict` when it names none.
fn mode(input: &ScoreInput<'_>) -> Result<(&'static str, Measure), String> {
    let word = read::word(input.config, "mode", "strict")?;
    MODES.into_iter().find(|(name, _)| *name == word).ok_or_else(|| {
        let names: Vec<&str> = MODES.iter().map(|(name, _)| *name).collect();
        format!("`mode` is `{word}`; it takes {}", names.join(", "))
    })
}

fn names(calls: &[Call]) -> Vec<&str> {
    calls.iter().map(|call| call.name.as_str()).collect()
}

fn count(pairs: &[Option<usize>]) -> usize {
    pairs.iter().flatten().count()
}

const fn all(holds: bool) -> f64 {
    if holds { 1.0 } else { 0.0 }
}

/// The same calls in the same order.
fn strict(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::in_order(expected, sent));
    (matched, all(matched == expected.len() && matched == sent.len()))
}

/// The expected calls in order, others allowed between them.
fn in_order(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::in_order(expected, sent));
    (matched, all(matched == expected.len()))
}

/// The same calls in any order.
fn unordered(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::paired(expected, sent));
    (matched, all(matched == expected.len() && matched == sent.len()))
}

/// Every sent call is an expected one.
fn subset(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::paired(expected, sent));
    (matched, all(matched == sent.len()))
}

/// Every expected call was sent.
fn superset(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::paired(expected, sent));
    (matched, all(matched == expected.len()))
}

/// The share of sent calls that were expected; 1 when neither side has a call.
fn precision(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::paired(expected, sent));
    (matched, share(matched, sent.len(), expected.is_empty()))
}

/// The share of expected calls that were sent; 1 when neither side has a call.
fn recall(expected: &[Call], sent: &[Call]) -> (usize, f64) {
    let matched = count(&calls::paired(expected, sent));
    (matched, share(matched, expected.len(), sent.is_empty()))
}

/// `matched` over `whole`; with no `whole`, 1 when the other side is empty too, else 0.
fn share(matched: usize, whole: usize, other_empty: bool) -> f64 {
    if whole == 0 { all(other_empty) } else { text::ratio(matched, whole) }
}

#[cfg(test)]
#[path = "trajectory_tests.rs"]
mod tests;
