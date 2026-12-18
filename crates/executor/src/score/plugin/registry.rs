//! Every plugin scorer of a run by its plugin and `scorer` name (D1407), so a run asks the plugin
//! its compile named: the scorer as the plugin's manifest
//! declares it, the host that answers it, the integrity `vibranium.lock` approved, which keys its
//! verdicts, and whether its inputs pass `redact.rules` (D1401). A scorer whose plugin the run
//! cannot use is kept with the reason, so its scores are `error` naming it (D1410).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_interfaces::{PluginHost, PluginScorer};

/// A scorer a plugin adds, with the host that answers it.
#[derive(Clone)]
pub struct ScorerPlugin {
    host: Arc<dyn PluginHost>,
    decl: PluginScorer,
    integrity: String,
    redacted: bool,
}

impl ScorerPlugin {
    /// `decl`, answered by `host`, whose installed files `vibranium.lock` approved as
    /// `integrity`; its inputs pass `redact.rules`.
    #[must_use]
    pub fn new(host: Arc<dyn PluginHost>, decl: PluginScorer, integrity: String) -> Self {
        Self { host, decl, integrity, redacted: true }
    }

    /// The same scorer, its inputs passing `redact.rules` only when `redacted` (D1401). Secret
    /// values, hidden values and credentials are masked either way.
    #[must_use]
    pub fn redacted(self, redacted: bool) -> Self {
        Self { redacted, ..self }
    }

    /// The host that answers it.
    pub(crate) fn host(&self) -> &dyn PluginHost {
        &*self.host
    }

    /// The scorer as the manifest declares it.
    pub(crate) const fn decl(&self) -> &PluginScorer {
        &self.decl
    }

    /// The integrity the lock approved.
    #[must_use]
    pub fn integrity(&self) -> &str {
        &self.integrity
    }

    /// Whether its inputs pass `redact.rules`.
    #[must_use]
    pub const fn is_redacted(&self) -> bool {
        self.redacted
    }
}

impl fmt::Debug for ScorerPlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScorerPlugin")
            .field("plugin", &self.host.manifest().id)
            .field("scorer", &self.decl.name)
            .field("redacted", &self.redacted)
            .finish_non_exhaustive()
    }
}

/// A scorer's key: its plugin's ID and its name.
type Key = (String, String);

/// The plugin scorers of a run by plugin and name, and why each one it cannot use is unusable.
#[derive(Clone, Debug, Default)]
pub struct PluginScorers {
    by_name: BTreeMap<Key, ScorerPlugin>,
    unusable: BTreeMap<Key, String>,
}

impl PluginScorers {
    /// No plugin scorers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// These scorers and `scorer`, under its plugin's ID and its own name.
    #[must_use]
    pub fn with(mut self, scorer: ScorerPlugin) -> Self {
        let key = (scorer.host.manifest().id.clone(), scorer.decl.name.clone());
        drop(self.unusable.remove(&key));
        drop(self.by_name.insert(key, scorer));
        self
    }

    /// These scorers, and the scorer `name`, which the plugin `plugin` adds and the run cannot
    /// use for `reason`.
    #[must_use]
    pub fn unusable(mut self, name: &str, (plugin, reason): (&str, &str)) -> Self {
        let reason = format!("{}: plugin `{plugin}` could not start: {reason}", Code::V5118);
        drop(self.unusable.insert((plugin.to_owned(), name.to_owned()), reason));
        self
    }

    /// Whether there are none, usable or not.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty() && self.unusable.is_empty()
    }

    /// The scorer `name`, which the plugin `plugin` adds.
    ///
    /// # Errors
    ///
    /// Why the run cannot use it, with V5118: its plugin is unusable, or the run has none
    /// adding it.
    pub fn get(&self, (name, plugin): (&str, &str)) -> Result<&ScorerPlugin, String> {
        let key = (plugin.to_owned(), name.to_owned());
        if let Some(scorer) = self.by_name.get(&key) {
            return Ok(scorer);
        }
        let missing = || {
            let code = Code::V5118;
            format!(
                "{code}: plugin `{plugin}` could not start: the run has no plugin `{plugin}` adding the scorer `{name}`"
            )
        };
        Err(self.unusable.get(&key).cloned().unwrap_or_else(missing))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
