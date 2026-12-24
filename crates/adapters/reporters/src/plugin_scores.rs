//! The run's plugin score totals (D1412): how many scores its scorer plugins gave, how many were
//! read from the verdict cache, what the plugins said they cost, and how many were `unknown` or
//! `error`, summed from each score's `raw.plugin` block. A cached verdict cost nothing this run.

use serde::Serialize;
use serde_json::Value;
use vc_model::{Score, ScorerName, Verdict};

use crate::collect::Collector;
use crate::score_view::{self, ScoreView};
use crate::text;

/// What the run's plugin scores gave: the run summary's `pluginScores`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PluginTally {
    /// Plugin scores seen; none means the run had none, and shows no totals.
    pub scores: usize,
    /// Scores whose verdict came from the verdict cache.
    pub cached: usize,
    /// USD the plugins said the scores cost; `None` when none said.
    pub cost: Option<f64>,
    /// Scores that are `unknown`.
    pub unknown: usize,
    /// Scores that are `error`.
    pub errors: usize,
}

impl PluginTally {
    /// The totals of `scores`, each counted once.
    /// A score is a plugin's when its scorer is no built-in name.
    pub fn of<'a>(scores: impl Iterator<Item = &'a ScoreView>) -> Self {
        let plugins = scores.filter(|score| ScorerName::from_key(&score.scorer).is_none());
        let tally = plugins.fold(Self::default(), Self::add);
        Self { cost: tally.cost.map(text::exact_usd), ..tally }
    }

    /// Adds `score` when it is a plugin's, its cost summed but not yet rounded.
    pub(crate) fn count(self, score: &ScoreView) -> Self {
        if ScorerName::from_key(&score.scorer).is_none() { self.add(score) } else { self }
    }

    /// The totals of the collector's tests and lifecycle actions.
    pub fn of_collected(collector: &Collector) -> Self {
        Self::of(score_view::collected(collector).iter())
    }

    fn add(mut self, score: &ScoreView) -> Self {
        self.scores += 1;
        self.unknown += usize::from(score.verdict == Verdict::Unknown.key());
        self.errors += usize::from(score.verdict == Verdict::Error.key());
        let cost = score.raw.pointer("/plugin/cost").and_then(Value::as_f64);
        match cost {
            _ if Score::cached(&score.raw) => self.cached += 1,
            Some(cost) => self.cost = Some(self.cost.unwrap_or(0.0) + cost),
            None => {}
        }
        self
    }

    /// The totals as JSON; `None` when the run had no plugin score.
    pub fn to_json(&self) -> Option<Value> {
        (self.scores > 0).then(|| serde_json::to_value(self).ok()).flatten()
    }

    /// `plugin scores: 4 · 2 cached · $0.0012 · 1 unknown · 1 error`, the cost only when a
    /// plugin gave one and the last two only when not zero; `None` when the run had none.
    pub fn line(&self) -> Option<String> {
        if self.scores == 0 {
            return None;
        }
        let mut parts = vec![self.scores.to_string(), format!("{} cached", self.cached)];
        parts.extend(self.cost.map(vc_model::usd_text));
        parts.extend((self.unknown > 0).then(|| format!("{} unknown", self.unknown)));
        parts.extend((self.errors > 0).then(|| text::count(self.errors, "error")));
        Some(format!("plugin scores: {}", parts.join(" · ")))
    }
}

#[cfg(test)]
#[path = "plugin_scores_tests.rs"]
mod tests;
