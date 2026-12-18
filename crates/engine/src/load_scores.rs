//! A mix test's score labels in a load run's report (D1393): for each label, the iterations that
//! scored it, the mean and nearest-rank p50, p95 and p99 of the values (E7's percentile, D1313),
//! the pass rate over the verdicts that are not `unknown`, and how many were `unknown`. A judge
//! or embedding score is never asked under load (D1250), so its label shows only `unknown`.

use serde_json::{Value, json};
use vc_executor::nearest_ranks;
use vc_loadtest::{ScoreTallies, ScoreTally};

use crate::load_report::counted;

/// One score label over a load run.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct LoadScore {
    /// The `expect.scores` label.
    pub label: String,
    /// The iterations that scored it.
    pub samples: u64,
    /// The mean of the values; `None` when no sample had one.
    pub mean: Option<f64>,
    /// The p50, p95 and p99 of the values; `None` when no sample had one.
    pub percentiles: Option<[f64; 3]>,
    /// Passes over passes, fails and errors; `None` when every sample was `unknown`.
    pub pass_rate: Option<f64>,
    /// The samples that were `unknown`.
    pub unknown: u64,
}

impl LoadScore {
    /// Every label of `tallies`, by label.
    pub(crate) fn all(tallies: &ScoreTallies) -> Vec<Self> {
        tallies.iter().map(|(label, tally)| Self::of(label, tally)).collect()
    }

    #[expect(clippy::cast_precision_loss, reason = "a mean or a share needs no more than f64's 52 bits of precision")]
    fn of(label: &str, tally: &ScoreTally) -> Self {
        let values = tally.values();
        let [passed, failed, errored] = tally.verdicts();
        let judged = passed.saturating_add(failed).saturating_add(errored);
        Self {
            label: label.to_owned(),
            samples: tally.samples(),
            mean: share(values.iter().sum(), values.len() as f64),
            percentiles: nearest_ranks(values, [50, 95, 99]),
            pass_rate: share(passed as f64, judged as f64),
            unknown: tally.unknown(),
        }
    }

    /// `score brief · 120 samples · mean 0.82 · p50 0.85 · p95 0.98 · p99 1.00 · pass 93.3% ·
    /// 4 unknown`, each part only when there is one.
    pub(crate) fn line(&self) -> String {
        let mut parts = vec![format!("score {}", self.label), counted(self.samples, "sample")];
        parts.extend(self.mean.map(|mean| format!("mean {mean:.2}")));
        if let Some([p50, p95, p99]) = self.percentiles {
            parts.push(format!("p50 {p50:.2} · p95 {p95:.2} · p99 {p99:.2}"));
        }
        parts.extend(self.pass_rate.map(|rate| format!("pass {:.1}%", rate * 100.0)));
        if self.unknown > 0 {
            parts.push(format!("{} unknown", self.unknown));
        }
        parts.join(" · ")
    }

    /// The label as `vc load --json` gives it; a number no sample had is null.
    pub(crate) fn json(&self) -> Value {
        let at = |index: usize| self.percentiles.map(|values| values[index]);
        json!({"label": self.label, "samples": self.samples, "mean": self.mean, "p50": at(0), "p95": at(1),
               "p99": at(2), "passRate": self.pass_rate, "unknown": self.unknown})
    }
}

/// `part / whole`; `None` when `whole` is 0.
fn share(part: f64, whole: f64) -> Option<f64> {
    (whole > 0.0).then(|| part / whole)
}

#[cfg(test)]
#[path = "load_scores_tests.rs"]
mod tests;
