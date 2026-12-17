//! Every model scorer by its `scorer` name (D1232): a plugin model scorer is one more entry (E9).

use std::collections::BTreeMap;
use std::sync::Arc;

use vc_model::ScorerName;

use super::ModelScorer;
use super::embedding::Embedding;
use super::judge::RubricJudge;

/// The model scorers by name.
#[derive(Clone, Debug, Default)]
pub struct ModelScorers {
    by_name: BTreeMap<&'static str, Arc<dyn ModelScorer>>,
}

impl ModelScorers {
    /// `judge` and `embedding`.
    #[must_use]
    pub fn standard() -> Self {
        Self::default()
            .with(ScorerName::Judge.key(), Arc::new(RubricJudge))
            .with(ScorerName::Embedding.key(), Arc::new(Embedding))
    }

    /// These scorers and `scorer` under `name`, in place of any scorer of that name.
    #[must_use]
    pub fn with(mut self, name: &'static str, scorer: Arc<dyn ModelScorer>) -> Self {
        let _: Option<Arc<dyn ModelScorer>> = self.by_name.insert(name, scorer);
        self
    }

    /// The scorer named `name`; `None` when none is registered under it.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&dyn ModelScorer> {
        self.by_name.get(name).map(AsRef::as_ref)
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
