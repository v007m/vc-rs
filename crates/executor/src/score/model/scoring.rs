//! What a run's model and plugin scores need besides the call they score (D1232, D1407).

use std::fmt;
use std::sync::Arc;

use vc_interfaces::VerdictStore;

use super::{Budget, ModelScorers};
use crate::ask::Desk;
use crate::score::PluginScorers;

/// A run's model and plugin scoring, which the engine sets in the pipeline's parts.
///
/// It holds the model scorers and the plugin scorers by name, the verdict cache when the run keeps one (D1245), the run's
/// judge budget (D1246), its simulated users' (D1372), its rewriters' with the desk that shares
/// their rewrites (D1463, D1465), and whether it is a load run, which judges none (D1250).
#[derive(Clone)]
pub struct ModelScoring {
    scorers: Arc<ModelScorers>,
    plugins: Arc<PluginScorers>,
    verdicts: Option<Arc<dyn VerdictStore>>,
    budget: Option<Budget>,
    users: Option<Budget>,
    paraphrase: Option<(Budget, Desk)>,
    load: bool,
}

impl ModelScoring {
    /// Scoring with `scorers` and no verdict cache.
    #[must_use]
    pub fn new(scorers: ModelScorers) -> Self {
        let plugins = Arc::new(PluginScorers::new());
        let (verdicts, budget, users, paraphrase) = (None, None, None, None);
        Self { scorers: Arc::new(scorers), plugins, verdicts, budget, users, paraphrase, load: false }
    }

    /// Scoring with `judge` and `embedding`.
    #[must_use]
    pub fn standard() -> Self {
        Self::new(ModelScorers::standard())
    }

    /// The same scoring asking `plugins`' hosts for the plugin scores (D1407).
    #[must_use]
    pub fn with_plugins(self, plugins: PluginScorers) -> Self {
        Self { plugins: Arc::new(plugins), ..self }
    }

    /// The same scoring keeping verdicts in `verdicts` between runs.
    #[must_use]
    pub fn with_verdicts(self, verdicts: Arc<dyn VerdictStore>) -> Self {
        Self { verdicts: Some(verdicts), ..self }
    }

    /// The same scoring drawing every call on `budget`; with none, calls are not counted.
    #[must_use]
    pub fn with_budget(self, budget: Budget) -> Self {
        Self { budget: Some(budget), ..self }
    }

    /// The same scoring drawing every simulated user's call on `users`; with none, they are
    /// not counted.
    #[must_use]
    pub fn with_users(self, users: Budget) -> Self {
        Self { users: Some(users), ..self }
    }

    /// The same scoring drawing every rewrite a `paraphrase` asks for on `budget`, each asked
    /// once a run at `desk` (D1463, D1465); with none, they are not counted or shared.
    #[must_use]
    pub fn with_paraphrase(self, budget: Budget, desk: Desk) -> Self {
        Self { paraphrase: Some((budget, desk)), ..self }
    }

    /// The same scoring for a load run, whose model and plugin scores are `unknown` with no
    /// call.
    #[must_use]
    pub fn for_load(self) -> Self {
        Self { load: true, ..self }
    }

    /// The run's judge budget; `None` when calls are not counted.
    #[must_use]
    pub const fn budget(&self) -> Option<&Budget> {
        self.budget.as_ref()
    }

    /// The run's simulated users' budget; `None` when their calls are not counted.
    #[must_use]
    pub const fn users(&self) -> Option<&Budget> {
        self.users.as_ref()
    }

    /// The run's rewriters' budget and its desk; `None` when rewrites are not counted or shared.
    #[must_use]
    pub const fn paraphrase(&self) -> Option<&(Budget, Desk)> {
        self.paraphrase.as_ref()
    }

    /// Whether this is a load run's.
    #[must_use]
    pub const fn load(&self) -> bool {
        self.load
    }

    /// The scorers by name.
    #[must_use]
    pub fn scorers(&self) -> &ModelScorers {
        &self.scorers
    }

    /// The plugin scorers by name.
    #[must_use]
    pub fn plugins(&self) -> &PluginScorers {
        &self.plugins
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
            .field("plugins", &self.plugins)
            .field("verdicts", &self.verdicts.is_some())
            .field("budget", &self.budget)
            .field("users", &self.users)
            .field("paraphrase", &self.paraphrase)
            .field("load", &self.load)
            .finish()
    }
}
