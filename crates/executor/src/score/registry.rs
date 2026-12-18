//! Every scorer by its `scorer` name (D1197): a plugin scorer is one more entry (E9).

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_model::ScorerName;

use super::Scorer;
use super::choice::Choice;
use super::constraints::Constraints;
use super::leak::Leak;
use super::matching::Matching;
use super::numeric::Numeric;
use super::refusal::Refusal;
use super::similarity::Similarity;
use super::tool_calls::ToolCalls;
use super::trajectory::Trajectory;

/// The scorers by name.
#[derive(Clone, Debug, Default)]
pub struct Scorers {
    by_name: BTreeMap<&'static str, Arc<dyn Scorer>>,
}

impl Scorers {
    /// Every built-in scorer.
    #[must_use]
    pub fn standard() -> Self {
        Self::default()
            .with(ScorerName::Match.key(), Arc::new(Matching))
            .with(ScorerName::Numeric.key(), Arc::new(Numeric))
            .with(ScorerName::Choice.key(), Arc::new(Choice))
            .with(ScorerName::Similarity.key(), Arc::new(Similarity))
            .with(ScorerName::ToolCalls.key(), Arc::new(ToolCalls))
            .with(ScorerName::Trajectory.key(), Arc::new(Trajectory))
            .with(ScorerName::Constraints.key(), Arc::new(Constraints))
            .with(ScorerName::Refusal.key(), Arc::new(Refusal))
            .with(ScorerName::Leak.key(), Arc::new(Leak))
    }

    /// These scorers and `scorer` under `name`, in place of any scorer of that name.
    #[must_use]
    pub fn with(mut self, name: &'static str, scorer: Arc<dyn Scorer>) -> Self {
        let _: Option<Arc<dyn Scorer>> = self.by_name.insert(name, scorer);
        self
    }

    /// The scorer named `name`; `None` when none is registered under it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&dyn Scorer> {
        self.by_name.get(name).map(AsRef::as_ref)
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
