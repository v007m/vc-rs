//! What an instance keeps for its test's summary (D1302, D1318): each score label's occurrences
//! in its last attempt, and each call it sent, combined into its [`InstanceSamples`] when it ends.

use std::collections::BTreeMap;

use serde_json::{Number, Value};
use vc_model::{CheckKind, CheckResult, Score, Segment, Verdict, scalar_text};

use super::job::{CallSample, InstanceSamples, LabelSample};
use crate::IterationCall;

/// The verdicts in the order they win when occurrences combine: one fail fails the sample.
const PRECEDENCE: [Verdict; 4] = [Verdict::Fail, Verdict::Error, Verdict::Unknown, Verdict::Pass];

/// The category of a choice that picked nothing (D1309).
const NONE: &str = "none";

/// An attempt's samples as they come in; [`Collector::clear`] starts the next attempt.
#[derive(Debug, Default)]
pub struct Collector {
    occurrences: BTreeMap<String, Vec<LabelSample>>,
    calls: Vec<CallSample>,
}

impl Collector {
    /// Takes in a body action's checks and the calls it sent.
    pub fn hear(&mut self, checks: &[CheckResult], calls: &[IterationCall]) {
        for (label, score) in checks.iter().filter_map(scored) {
            self.occurrences.entry(label.to_owned()).or_default().push(occurrence(score));
        }
        self.calls.extend(calls.iter().map(|call| CallSample::new(call.elapsed, call.ai)));
    }

    /// Forgets the attempt: only the last one counts (D1302).
    pub fn clear(&mut self) {
        self.occurrences.clear();
        self.calls.clear();
    }

    /// Each label's occurrences combined all-must-pass, and the calls.
    pub fn samples(&self) -> InstanceSamples {
        let labels = self.occurrences.iter().map(|(label, found)| (label.clone(), combined(found))).collect();
        InstanceSamples { labels, calls: self.calls.clone() }
    }
}

/// A score check's label and score.
fn scored(check: &CheckResult) -> Option<(&str, &Score)> {
    let score = check.score.as_ref().filter(|_| check.kind == CheckKind::Score)?;
    match check.target.as_ref()?.segments.as_slice() {
        [Segment::Key(label)] => Some((label, score)),
        _ => None,
    }
}

fn occurrence(score: &Score) -> LabelSample {
    LabelSample {
        verdict: score.verdict,
        value: score.value.clone(),
        weight: score.weight.clone(),
        gates: score.gates,
        categories: categories(score),
    }
}

/// Fail if any occurrence failed, else error, else unknown, else pass; the mean of the values;
/// the last occurrence's weight and gating; every category.
fn combined(found: &[LabelSample]) -> LabelSample {
    let verdict = PRECEDENCE.into_iter().find(|verdict| found.iter().any(|one| one.verdict == *verdict));
    let categories = found.iter().flat_map(|one| one.categories.iter().cloned()).collect();
    let last = found.last();
    LabelSample {
        verdict: verdict.unwrap_or(Verdict::Pass),
        value: mean(found),
        weight: last.map_or_else(|| Number::from(1), |one| one.weight.clone()),
        gates: last.is_none_or(|one| one.gates),
        categories,
    }
}

/// The mean of the values the occurrences have; a single value is kept as it is.
fn mean(found: &[LabelSample]) -> Option<Number> {
    let values: Vec<&Number> = found.iter().filter_map(|one| one.value.as_ref()).collect();
    if let [only] = values.as_slice() {
        return Some((*only).clone());
    }
    let numbers: Vec<f64> = values.iter().filter_map(|value| value.as_f64()).collect();
    let count = u32::try_from(numbers.len()).ok().filter(|&count| count > 0)?;
    Number::from_f64(numbers.iter().sum::<f64>() / f64::from(count))
}

/// The score's categories (D1309, D1331): what its scorer's pointer finds in `raw`, a null as
/// `none`; its verdict word when the scorer has no pointer.
fn categories(score: &Score) -> Vec<String> {
    let pointer = score.category_pointer();
    if pointer.is_empty() {
        return vec![score.verdict.key().to_owned()];
    }
    let words: Vec<&str> = pointer.split('/').skip(1).collect();
    let mut found = Vec::new();
    at(&score.raw, &words, &mut found);
    if found.is_empty() && score.by_plugin() {
        return vec![score.verdict.key().to_owned()];
    }
    found.into_iter().map(|value| if value.is_null() { NONE.to_owned() } else { scalar_text(value) }).collect()
}

/// Every value at `words` under `value`; a `*` word takes each item of a list.
fn at<'v>(value: &'v Value, words: &[&str], found: &mut Vec<&'v Value>) {
    let Some((word, rest)) = words.split_first() else { return found.push(value) };
    if *word == "*" {
        for item in value.as_array().into_iter().flatten() {
            at(item, rest, found);
        }
    } else if let Some(next) = value.get(*word) {
        at(next, rest, found);
    }
}

#[cfg(test)]
#[path = "samples_tests.rs"]
mod tests;
