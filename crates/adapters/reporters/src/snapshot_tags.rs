//! A snapshot's rollup by tag (D1452, D1498): counted again from its instances and summaries,
//! each with its test's and file's tags, so `vc report --by-tag` rolls up a namespace the run
//! did not name, and a snapshot from before the rollup was kept.

use vc_model::{SummaryStatus, TagRollup, TaggedRun};

use crate::RunSnapshot;

impl RunSnapshot {
    /// The rollup of each of `namespaces`, in the order given.
    #[must_use]
    pub fn rollups(&self, namespaces: &[String]) -> Vec<TagRollup> {
        self.tagged().rollups(namespaces)
    }

    /// The same snapshot, its rollup by tag counted again for each known namespace present,
    /// each one it held, then each of `named` (D1452).
    #[must_use]
    pub fn with_named(mut self, named: &[String]) -> Self {
        let held = self.by_tag.iter().map(|rollup| rollup.namespace.clone());
        let wanted: Vec<String> = held.chain(named.iter().cloned()).collect();
        let tagged = self.tagged();
        self.by_tag = tagged.rollups(&tagged.namespaces(&wanted));
        self
    }

    fn tagged(&self) -> TaggedRun {
        let mut tagged = TaggedRun::default();
        for test in &self.tests {
            tagged.instance(&test.id, test.tags.iter().cloned(), test.status);
        }
        let failed = self.summaries.iter().filter(|summary| summary.status == SummaryStatus::Failed);
        failed.for_each(|summary| tagged.failed_summary(summary.tags.iter().cloned()));
        tagged
    }
}

#[cfg(test)]
#[path = "snapshot_tags_tests.rs"]
mod tests;
