//! The run's totals lines under its counts (D1294, D1425, D1468): `judges:`, `plugin scores:` and
//! `paraphrases:`, as the console prints them. [`Tallies`] gathers them from the events for a
//! view that shows them apart from the console, such as the TUI's Overview (D1571, D1588).

use std::sync::Arc;

use vc_model::Event;

use crate::collect::Collector;
use crate::context::SystemStopwatch;
use crate::judges::JudgeTally;
use crate::paraphrases::ParaphraseTally;
use crate::plugin_scores::PluginTally;

/// The totals lines of what `collector` gathered, in the console's order, those the run had.
pub fn lines(collector: &Collector) -> Vec<String> {
    let judges = JudgeTally::of_collected(collector).line();
    let plugins = PluginTally::of_collected(collector).line();
    let paraphrases = ParaphraseTally::of_collected(collector).line();
    [judges, plugins, paraphrases].into_iter().flatten().collect()
}

/// A run's events, gathered for its totals lines.
#[derive(Debug)]
pub struct Tallies {
    collector: Collector,
}

impl Default for Tallies {
    fn default() -> Self {
        Self { collector: Collector::new(Arc::new(SystemStopwatch::start())) }
    }
}

impl Tallies {
    /// Takes the run's next event.
    pub fn take(&mut self, event: &Event) {
        self.collector.take(event);
    }

    /// The `judges:`, `plugin scores:` and `paraphrases:` lines, worded as the console words them;
    /// only those the run had.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        lines(&self.collector)
    }
}

#[cfg(test)]
#[path = "tallies_tests.rs"]
mod tests;
