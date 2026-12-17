//! The run's judge totals (D1247): what its model scores (`judge`, `embedding`) asked and cost,
//! summed from each score's detail, so no event carries them. A verdict read from the cache asked
//! nothing in this run: it counts as cached, and its kept calls and cost do not count (D1289).

use serde::Serialize;
use serde_json::Value;
use vc_model::{CheckResult, Score, ScorerName, Verdict};

use crate::collect::Collector;
use crate::score_view::ScoreView;
use crate::text;
use crate::view::{RunSnapshot, TestView};

/// Picodollars per USD, the unit a cost is summed in so that it adds up exactly.
const PER_USD: f64 = 1e12;

/// What the run's model scores asked and got: the run summary's `judges` (D1294).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JudgeTally {
    /// Model scores seen; none means the run had no model score, and shows no totals.
    #[serde(skip)]
    scores: usize,
    /// Calls sent in this run.
    pub calls: usize,
    /// Scores whose verdict came from the verdict cache.
    pub cached: usize,
    /// USD the calls cost; `None` when no call was priced.
    pub cost: Option<f64>,
    /// Scores that are `unknown`.
    pub unknown: usize,
    /// Scores the run's budget refused (D1291), which are `unknown` too.
    pub refused: usize,
    /// Whether the run's budget was spent.
    pub budget_spent: bool,
}

impl JudgeTally {
    /// The totals of `scores`, each counted once.
    pub fn of<'a>(scores: impl Iterator<Item = &'a ScoreView>) -> Self {
        let mut tally = Self::default();
        for score in scores.filter(|score| is_model(&score.scorer)) {
            tally.add(score);
        }
        tally.cost = tally.cost.map(|cost| (cost * PER_USD).round() / PER_USD);
        tally
    }

    /// The totals of the scores among `checks`.
    pub fn of_checks<'a>(checks: impl Iterator<Item = &'a CheckResult>) -> Self {
        let scores: Vec<ScoreView> = checks.filter_map(|check| check.score.as_ref().map(ScoreView::of)).collect();
        Self::of(scores.iter())
    }

    /// The totals of the collector's tests and lifecycle actions.
    pub fn of_collected(collector: &Collector) -> Self {
        let steps = collector.tests.iter().flat_map(|record| &record.steps).chain(&collector.lifecycle);
        Self::of_checks(steps.flat_map(|step| &step.checks))
    }

    /// The totals of a snapshot's tests and lifecycle actions.
    pub fn of_snapshot(snapshot: &RunSnapshot) -> Self {
        let lifecycle = snapshot.lifecycle.iter().flat_map(|step| &step.checks);
        let checks = snapshot.tests.iter().flat_map(TestView::checks).chain(lifecycle);
        Self::of(checks.filter_map(|check| check.score.as_ref()))
    }

    fn add(&mut self, score: &ScoreView) {
        self.scores += 1;
        let block = block(&score.raw);
        let refused = block.and_then(|block| block.get("budgetSpent")).and_then(Value::as_bool) == Some(true);
        self.unknown += usize::from(score.verdict == Verdict::Unknown.key());
        self.refused += usize::from(refused);
        self.budget_spent |= refused;
        if Score::cached(&score.raw) {
            self.cached += 1;
            return;
        }
        let calls = block.and_then(|block| block.get("calls")).and_then(Value::as_u64);
        self.calls += calls.and_then(|calls| usize::try_from(calls).ok()).unwrap_or(0);
        if let Some(cost) = block.and_then(|block| block.get("cost")).and_then(Value::as_f64) {
            self.cost = Some(self.cost.unwrap_or(0.0) + cost);
        }
    }

    /// Whether the run had a model score.
    pub const fn ran(&self) -> bool {
        self.scores > 0
    }

    /// The totals as JSON; `None` when the run had no model score.
    pub fn to_json(&self) -> Option<Value> {
        self.ran().then(|| serde_json::to_value(self).ok()).flatten()
    }

    /// `judges: 48 calls · 12 cached · $0.0213 · 2 unknown · 1 refused`, the cost only when a
    /// call was priced and the last two only when not zero; `None` when the run had no model
    /// score.
    pub fn line(&self) -> Option<String> {
        if !self.ran() {
            return None;
        }
        let mut parts = vec![text::count(self.calls, "call"), format!("{} cached", self.cached)];
        parts.extend(self.cost.map(usd));
        parts.extend((self.unknown > 0).then(|| format!("{} unknown", self.unknown)));
        parts.extend((self.refused > 0).then(|| format!("{} refused", self.refused)));
        Some(format!("judges: {}", parts.join(" · ")))
    }
}

/// Whether `scorer` asks a model (D1232).
fn is_model(scorer: &str) -> bool {
    ScorerName::from_key(scorer).is_some_and(ScorerName::is_model)
}

/// The scorer's block of `raw`: its one object, `judge` or `embedding`.
fn block(raw: &Value) -> Option<&serde_json::Map<String, Value>> {
    raw.as_object()?.values().next()?.as_object()
}

/// `$0.0213`; `<$0.0001` for a cost too small to show in four places.
fn usd(cost: f64) -> String {
    if cost > 0.0 && cost < 0.000_05 { "<$0.0001".to_owned() } else { format!("${cost:.4}") }
}

#[cfg(test)]
#[path = "judges_tests.rs"]
mod tests;
