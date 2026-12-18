//! A mix test's score labels over some span (D1393): each label's verdicts and values, so the
//! load report gives every score entry a reader, measured-only ones included. A judge or
//! embedding score is never asked under load (D1250), so it counts only as `unknown`.

use std::collections::BTreeMap;

use serde_json::Number;
use vc_executor::LabelSample;
use vc_model::Verdict;

/// One label's samples: how many had each verdict, and every value, in the order they came.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScoreTally {
    samples: u64,
    passed: u64,
    failed: u64,
    errored: u64,
    unknown: u64,
    values: Vec<f64>,
}

/// Each label's tally, by label.
pub type ScoreTallies = BTreeMap<String, ScoreTally>;

impl ScoreTally {
    /// Counts one iteration's sample of the label.
    pub fn record(&mut self, sample: &LabelSample) {
        self.samples = self.samples.saturating_add(1);
        let count = match sample.verdict {
            Verdict::Pass => &mut self.passed,
            Verdict::Fail => &mut self.failed,
            Verdict::Error => &mut self.errored,
            Verdict::Unknown => &mut self.unknown,
        };
        *count = count.saturating_add(1);
        self.values.extend(sample.value.as_ref().and_then(Number::as_f64));
    }

    /// Adds every sample of `other`.
    pub fn merge(&mut self, other: &Self) {
        self.samples = self.samples.saturating_add(other.samples);
        self.passed = self.passed.saturating_add(other.passed);
        self.failed = self.failed.saturating_add(other.failed);
        self.errored = self.errored.saturating_add(other.errored);
        self.unknown = self.unknown.saturating_add(other.unknown);
        self.values.extend_from_slice(&other.values);
    }

    /// How many iterations scored the label.
    #[must_use]
    pub const fn samples(&self) -> u64 {
        self.samples
    }

    /// How many passed, failed and could not be scored (`error`).
    #[must_use]
    pub const fn verdicts(&self) -> [u64; 3] {
        [self.passed, self.failed, self.errored]
    }

    /// How many were `unknown`.
    #[must_use]
    pub const fn unknown(&self) -> u64 {
        self.unknown
    }

    /// The values of the samples that had one.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.values
    }
}

/// Counts each of `scores`, one iteration's samples by label, in `tallies`.
pub fn record_scores(tallies: &mut ScoreTallies, scores: &BTreeMap<String, LabelSample>) {
    for (label, sample) in scores {
        tallies.entry(label.clone()).or_default().record(sample);
    }
}

/// Adds every label of `other` to `tallies`.
pub fn merge_scores(tallies: &mut ScoreTallies, other: &ScoreTallies) {
    for (label, tally) in other {
        tallies.entry(label.clone()).or_default().merge(tally);
    }
}

#[cfg(test)]
#[path = "score_tally_tests.rs"]
mod tests;
