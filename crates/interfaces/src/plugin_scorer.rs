//! A scorer a scorer plugin adds (D1395): what its manifest's `scorers` list says about it.

use std::time::Duration;

use serde_json::{Number, Value};
use vc_model::PluginScorerOf;

/// The threshold in force when neither the manifest nor the entry writes one.
pub const SCORER_THRESHOLD: f64 = 0.5;

/// How long a plugin has to answer `scorer/score` when the manifest writes no `timeout`.
pub const SCORER_TIMEOUT: Duration = Duration::from_secs(30);

/// One scorer a scorer plugin adds (D1395): its name, what it scores, its default threshold, its
/// deadline, whether its verdicts are cached, and the JSON Schema an entry's own keys must fit.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "manifest data read by the plugins adapter and the engine; every user is in this repo (D160)"
)]
pub struct PluginScorer {
    /// The `scorer` value an entry writes, a camelCase word: `toxicity`.
    pub name: String,
    /// What it scores; `text` unless the manifest says otherwise.
    pub of: PluginScorerOf,
    /// The threshold the manifest writes, from 0 to 1; `None` keeps [`SCORER_THRESHOLD`].
    pub threshold: Option<Number>,
    /// How long the plugin has to answer each `scorer/score`, from 1s to 5m.
    pub timeout: Duration,
    /// Whether its verdicts are kept in the verdict cache (D1408).
    pub cache: bool,
    /// The JSON Schema an entry's keys besides `scorer`, `of`, `threshold` and `weight` fit.
    pub schema: Value,
}

impl PluginScorer {
    /// The threshold in force when the entry writes none: the manifest's, else
    /// [`SCORER_THRESHOLD`].
    #[must_use]
    pub fn default_threshold(&self) -> f64 {
        self.threshold.as_ref().and_then(Number::as_f64).unwrap_or(SCORER_THRESHOLD)
    }
}
