//! What a run's model scores need besides the call they score (D1232).

use std::sync::Arc;

use super::ModelScorers;

/// A run's model scoring: the scorers by name. The engine sets it in the pipeline's parts.
#[derive(Clone, Debug)]
pub struct ModelScoring {
    scorers: Arc<ModelScorers>,
}

impl ModelScoring {
    /// Scoring with `scorers`.
    #[must_use]
    pub fn new(scorers: ModelScorers) -> Self {
        Self { scorers: Arc::new(scorers) }
    }

    /// Scoring with `judge` and `embedding`.
    #[must_use]
    pub fn standard() -> Self {
        Self::new(ModelScorers::standard())
    }

    /// The scorers by name.
    #[must_use]
    pub fn scorers(&self) -> &ModelScorers {
        &self.scorers
    }
}
