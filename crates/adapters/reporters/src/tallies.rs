//! The run's totals lines under its counts (D1294, D1425, D1468): `judges:`, `plugin scores:` and
//! `paraphrases:`, as the console prints them. [`Tallies`] counts them from the events for a
//! view that shows them apart from the console, such as the TUI's Overview (D1571, D1588).

use std::collections::HashMap;

use vc_model::{ActionId, ActionOutcome, Event, InstanceId, OwnerKey, ScorerName};

use crate::collect::Collector;
use crate::judges::JudgeTally;
use crate::paraphrases::{self, ParaphraseTally};
use crate::plugin_scores::PluginTally;
use crate::score_view::ScoreView;
use crate::text;

/// The totals lines of what `collector` gathered, in the console's order, those the run had.
pub fn lines(collector: &Collector) -> Vec<String> {
    let judges = JudgeTally::of_collected(collector).line();
    let plugins = PluginTally::of_collected(collector).line();
    let paraphrases = ParaphraseTally::of_collected(collector).line();
    [judges, plugins, paraphrases].into_iter().flatten().collect()
}

/// A run's totals lines, counted as its events come (D1630).
///
/// Only the model and plugin scores of the actions and instances not finished yet are kept,
/// and the lifecycle actions' scores, which the totals sum after the tests' as a `Collector`
/// orders them; everything else is a count. Its lines are those `tallies::lines` gives for the
/// same events.
#[derive(Debug, Default)]
pub struct Tallies {
    /// The scores of each action not finished yet.
    pending: HashMap<(OwnerKey, ActionId), Vec<ScoreView>>,
    /// The scores and rewrite failures of each instance's finished actions, until it finishes.
    open: HashMap<InstanceId, Steps>,
    /// The lifecycle actions' scores, in the order they finished.
    lifecycle: Vec<ScoreView>,
    /// The finished instances' judge totals, in the order they finished.
    judges: JudgeTally,
    /// The finished instances' plugin totals, in the order they finished.
    plugins: PluginTally,
    /// The rewrites asked for and the actions that failed for want of one.
    paraphrases: ParaphraseTally,
}

/// What one instance's finished actions add to the totals once it finishes.
#[derive(Debug, Default)]
struct Steps {
    scores: Vec<ScoreView>,
    unmade: usize,
}

impl Tallies {
    /// Takes the run's next event.
    pub fn take(&mut self, event: &Event) {
        match event {
            Event::CheckEvaluated { action, owner, check } => {
                if let Some(score) = check.score.as_ref().filter(|score| counted(&score.scorer)) {
                    self.pending.entry((*owner, *action)).or_default().push(ScoreView::of(score));
                }
            }
            Event::ActionFinished { action, owner, outcome } => self.finish_action(*action, *owner, outcome),
            Event::TestFinished { result } => self.finish_test(result.instance),
            Event::Exchanged { asked, .. } => asked.iter().for_each(|note| self.paraphrases.add(note)),
            _ => {}
        }
    }

    fn finish_action(&mut self, action: ActionId, owner: OwnerKey, outcome: &ActionOutcome) {
        let scores = self.pending.remove(&(owner, action)).unwrap_or_default();
        let unmade = usize::from(paraphrases::unmade_outcome(outcome));
        match owner {
            OwnerKey::Instance(instance) => {
                let steps = self.open.entry(instance).or_default();
                steps.scores.extend(scores);
                steps.unmade += unmade;
            }
            OwnerKey::Run | OwnerKey::File(_) => {
                self.lifecycle.extend(scores);
                self.paraphrases.failed += unmade;
            }
        }
    }

    fn finish_test(&mut self, instance: Option<InstanceId>) {
        let Some(steps) = instance.and_then(|instance| self.open.remove(&instance)) else { return };
        for score in &steps.scores {
            self.judges.count(score);
        }
        self.plugins = steps.scores.iter().fold(std::mem::take(&mut self.plugins), PluginTally::count);
        self.paraphrases.failed += steps.unmade;
    }

    /// The `judges:`, `plugin scores:` and `paraphrases:` lines, worded as the console words them;
    /// only those the run had.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut judges = self.judges.clone();
        for score in &self.lifecycle {
            judges.count(score);
        }
        let mut plugins = self.lifecycle.iter().fold(self.plugins.clone(), PluginTally::count);
        judges.cost = judges.cost.map(text::exact_usd);
        plugins.cost = plugins.cost.map(text::exact_usd);
        [judges.line(), plugins.line(), self.paraphrases.line()].into_iter().flatten().collect()
    }
}

/// Whether a totals line counts a score by `scorer`: a model's or a plugin's, not a built-in
/// deterministic scorer's.
fn counted(scorer: &str) -> bool {
    ScorerName::from_key(scorer).is_none_or(ScorerName::is_model)
}

#[cfg(test)]
#[path = "tallies_tests.rs"]
mod tests;
