//! The verdict cache of a run's model scores (D1245): the `verdicts` table of
//! `.vibranium/cache.db`, under the cache's key. A run whose program has a `judge`, `embedding`
//! or plugin score (D1408), or a call that asks a `paraphrase` (D1464, sealed like a verdict),
//! keeps verdicts unless it says `--no-cache`; with no key, the scores are judged afresh and the
//! run says so in a V5113 notice. A host that brings its own cache store keeps no verdicts. Every
//! run, and every call outside one, draws on its own judge, users and paraphrase budgets.

use std::sync::Arc;

use vc_adapter_store::SqliteCache;
use vc_executor::{Budget, Desk, ModelScoring};
use vc_interfaces::{Environment, VerdictStore};
use vc_model::{Check, Matcher, Program};

use super::{CACHE, store_error};
use crate::plan::Prepared;
use crate::{Engine, EngineError};

/// The verdict cache, as the executor holds it.
type Verdicts = Arc<dyn VerdictStore>;

impl Engine {
    /// The model scoring of a run of `prepared`, drawing on the run's judge budget (D1246), with
    /// the verdict cache unless `no_cache` says otherwise or no score asks a model, and the
    /// notice of a cache that is off.
    pub(crate) fn model_scoring(&self, prepared: &Prepared, no_cache: bool) -> (ModelScoring, Vec<String>) {
        let scoring = budgeted(&prepared.program);
        if no_cache || !asks_models(&prepared.program) {
            return (scoring, Vec::new());
        }
        match self.verdict_store(prepared.environment.as_ref()) {
            Ok(Some(verdicts)) => (scoring.with_verdicts(verdicts), Vec::new()),
            Ok(None) => (scoring, Vec::new()),
            Err(error) => (scoring, vec![off(&error)]),
        }
    }

    /// Removes every verdict: how many went, or a notice saying why none did.
    pub(super) fn verdicts_clear(&self, environment: &dyn Environment) -> (usize, Vec<String>) {
        let cleared = self.verdict_store(environment).and_then(|verdicts| {
            verdicts.map_or(Ok(0), |verdicts| verdicts.clear().map_err(|error| store_error(&error)))
        });
        match cleared {
            Ok(count) => (count, Vec::new()),
            Err(error) => (0, vec![format!("{error}; the model scores' verdicts were not cleared")]),
        }
    }

    /// `.vibranium/cache.db` under the key; `None` when the builder set a cache store.
    fn verdict_store(&self, environment: &dyn Environment) -> Result<Option<Verdicts>, EngineError> {
        if self.cache.is_some() {
            return Ok(None);
        }
        let secret = self.cache_secret(environment)?;
        let store = SqliteCache::open(&crate::paths::under(self.root(), CACHE), &secret)
            .map_err(|error| store_error(&error))?;
        Ok(Some(Arc::new(store)))
    }
}

/// The standard model scoring, drawing on `program`'s `ai.budget`, with the run's rewrite desk.
/// Call it within a Tokio runtime: each budget and the desk are actor tasks.
pub fn budgeted(program: &Program) -> ModelScoring {
    let budget = program.config.ai_budget;
    let scoring = ModelScoring::standard().with_budget(Budget::spawn(budget)).with_users(Budget::users(budget.users));
    scoring.with_paraphrase(Budget::paraphrase(budget.paraphrase), Desk::spawn())
}

/// Whether any check of `program` is a `judge`, `embedding` or plugin score, or any call asks a
/// `paraphrase` (D1464).
pub fn asks_models(program: &Program) -> bool {
    let tests = program.tests.values().flat_map(|test| &test.expect.checks);
    let apis = program.apis.values().flat_map(|api| &api.expect.checks);
    let actions = program.actions.iter().flat_map(|action| &action.expect.checks);
    tests.chain(apis).chain(actions).any(asks_model) || program.actions.iter().any(|action| action.asks)
}

/// Whether `check` is a score whose verdict the cache keeps: a model's or a plugin's (D1408).
fn asks_model(check: &Check) -> bool {
    matches!(&check.matcher, Matcher::Score(spec) if spec.model.is_some() || spec.plugin.is_some())
}

/// A verdict cache that is off, as a run's notice: the run goes on, judging afresh.
fn off(error: &EngineError) -> String {
    let help = error.help().map(|help| format!(" ({help})")).unwrap_or_default();
    format!("{error}; model and plugin scores are judged afresh this run{help}")
}
