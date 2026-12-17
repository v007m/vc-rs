//! What a run's model scores need besides the call they score (D1232).

use std::fmt;
use std::sync::Arc;

use vc_interfaces::VerdictStore;

use super::ModelScorers;

/// A run's model scoring: the scorers by name, and the verdict cache when the run keeps one
/// (D1245). The engine sets it in the pipeline's parts.
#[derive(Clone)]
pub struct ModelScoring {
    scorers: Arc<ModelScorers>,
    verdicts: Option<Arc<dyn VerdictStore>>,
}

impl ModelScoring {
    /// Scoring with `scorers` and no verdict cache.
    #[must_use]
    pub fn new(scorers: ModelScorers) -> Self {
        Self { scorers: Arc::new(scorers), verdicts: None }
    }

    /// Scoring with `judge` and `embedding`.
    #[must_use]
    pub fn standard() -> Self {
        Self::new(ModelScorers::standard())
    }

    /// The same scoring keeping verdicts in `verdicts` between runs.
    #[must_use]
    pub fn with_verdicts(self, verdicts: Arc<dyn VerdictStore>) -> Self {
        Self { verdicts: Some(verdicts), ..self }
    }

    /// The scorers by name.
    #[must_use]
    pub fn scorers(&self) -> &ModelScorers {
        &self.scorers
    }

    /// The verdict cache; `None` when the run keeps none.
    #[must_use]
    pub fn verdicts(&self) -> Option<&dyn VerdictStore> {
        self.verdicts.as_deref()
    }
}

impl fmt::Debug for ModelScoring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelScoring")
            .field("scorers", &self.scorers)
            .field("verdicts", &self.verdicts.is_some())
            .finish()
    }
}
