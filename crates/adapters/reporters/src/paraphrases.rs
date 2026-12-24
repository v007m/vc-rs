//! The run's paraphrase totals (D1468): what its asking pipes got, from the notes on each call's
//! first exchange, and how many calls failed for want of a rewrite (V5159). A rewrite read from
//! the cache or shared by another call of the run counts as cached, at no cost.

use serde::Serialize;
use serde_json::{Value, json};
use vc_model::{ActionOutcome, AskedNote};

use crate::collect::{Collector, StepRecord};
use crate::text;

/// The code of a call that failed for want of a rewrite.
const UNMADE: &str = "V5159";

/// What the run's paraphrases asked and cost: the run summary's `paraphrases`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ParaphraseTally {
    /// Rewriter calls sent in this run.
    pub calls: usize,
    /// Rewrites from the cache or another call of the run.
    pub cached: usize,
    /// USD the calls cost; `None` when no call was priced.
    pub cost: Option<f64>,
    /// Calls that failed with V5159.
    pub failed: usize,
}

impl ParaphraseTally {
    /// The totals of the collector's notes and actions.
    pub fn of_collected(collector: &Collector) -> Self {
        let mut tally = Self::default();
        for note in &collector.asked {
            tally.add(note);
        }
        let steps = collector.tests.iter().flat_map(|test| &test.steps).chain(&collector.lifecycle);
        tally.failed = steps.filter(|step| unmade(step)).count();
        tally
    }

    /// Counts what one asking pipe got.
    pub(crate) fn add(&mut self, note: &AskedNote) {
        if note.cached {
            self.cached += 1;
            return;
        }
        self.calls += 1;
        if let Some(cost) = note.cost {
            self.cost = Some(text::exact_usd(self.cost.unwrap_or(0.0) + vc_model::picodollars_usd(cost)));
        }
    }

    /// Whether any call asked for a rewrite.
    pub const fn ran(&self) -> bool {
        self.calls + self.cached + self.failed > 0
    }

    /// The totals as JSON; `None` when no call asked for a rewrite.
    pub fn to_json(&self) -> Option<Value> {
        self.ran().then(|| serde_json::to_value(self).ok()).flatten()
    }

    /// `paraphrases: 40 calls · 120 cached · $0.0031 · 1 failed`, the cost only when a call was
    /// priced and the failures only when not zero; `None` when no call asked for a rewrite.
    pub fn line(&self) -> Option<String> {
        if !self.ran() {
            return None;
        }
        let mut parts = vec![text::count(self.calls, "call"), format!("{} cached", self.cached)];
        parts.extend(self.cost.map(vc_model::usd_text));
        parts.extend((self.failed > 0).then(|| format!("{} failed", self.failed)));
        Some(format!("paraphrases: {}", parts.join(" · ")))
    }
}

/// The notes as the `exchanged` line's `asked`, each cost in USD.
pub fn asked_json(notes: &[AskedNote]) -> Value {
    let note = |note: &AskedNote| {
        json!({
            "pipe": note.pipe,
            "api": note.api,
            "model": note.model,
            "variant": note.variant,
            "cached": note.cached,
            "cost": note.cost.map(vc_model::picodollars_usd),
            "rewritesHash": note.rewrites_hash,
        })
    };
    Value::Array(notes.iter().map(note).collect())
}

/// Whether `step` failed for want of a rewrite.
fn unmade(step: &StepRecord) -> bool {
    unmade_outcome(&step.outcome)
}

/// Whether an action that ended as `outcome` failed for want of a rewrite.
pub fn unmade_outcome(outcome: &ActionOutcome) -> bool {
    matches!(outcome, ActionOutcome::Failed(failure) if failure.code.as_deref() == Some(UNMADE))
}

#[cfg(test)]
#[path = "paraphrases_tests.rs"]
mod tests;
