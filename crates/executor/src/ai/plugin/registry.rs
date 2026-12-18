//! The format plugins a run reads answers with, by format and plugin, and why the others
//! cannot read (D1427, D1436).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_interfaces::PluginHost;
use vc_model::Failure;

/// A plugin that reads answers, with its lock integrity (part of a verdict's key) and whether
/// what it is sent passes `redact.rules` (D1434).
#[derive(Clone)]
pub struct FormatPlugin {
    host: Arc<dyn PluginHost>,
    integrity: String,
    redacted: bool,
}

impl FormatPlugin {
    /// The plugin `host`, locked at `integrity`; it is sent the response masked by the rules.
    #[must_use]
    pub fn new(host: Arc<dyn PluginHost>, integrity: String) -> Self {
        Self { host, integrity, redacted: true }
    }

    /// The same plugin, sent the response by the rules only when `redacted`: the manifest and
    /// the lock must both say `redacted: false` for it to be `false`.
    #[must_use]
    pub fn redacted(self, redacted: bool) -> Self {
        Self { redacted, ..self }
    }

    pub(crate) fn host(&self) -> &dyn PluginHost {
        &*self.host
    }

    /// The plugin's integrity in `vibranium.lock`.
    #[must_use]
    pub fn integrity(&self) -> &str {
        &self.integrity
    }

    /// Whether the response it is sent passes `redact.rules` first.
    #[must_use]
    pub const fn is_redacted(&self) -> bool {
        self.redacted
    }
}

impl fmt::Debug for FormatPlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormatPlugin")
            .field("plugin", &self.host.manifest().id)
            .field("redacted", &self.redacted)
            .finish_non_exhaustive()
    }
}

/// A format's plugin and name.
type Key = (String, String);

/// Every format a plugin reads for the run, and why each one it cannot read cannot (V5118).
#[derive(Clone, Debug, Default)]
pub struct PluginFormats {
    readers: BTreeMap<Key, FormatPlugin>,
    refused: BTreeMap<Key, String>,
}

impl PluginFormats {
    /// No format plugins.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// These and the format `name`, read by `plugin`.
    #[must_use]
    pub fn with(mut self, name: &str, plugin: FormatPlugin) -> Self {
        let key = (plugin.host.manifest().id.clone(), name.to_owned());
        drop(self.refused.remove(&key));
        drop(self.readers.insert(key, plugin));
        self
    }

    /// These, and the format `name` of `plugin`, which cannot read for `reason`.
    #[must_use]
    pub fn unusable(mut self, name: &str, (plugin, reason): (&str, &str)) -> Self {
        drop(self.refused.insert((plugin.to_owned(), name.to_owned()), reason.to_owned()));
        self
    }

    /// The plugin reading the format `name` of `plugin`.
    ///
    /// # Errors
    ///
    /// V5118 with why it cannot: the reason given, or that the run has no such plugin.
    pub fn get(&self, (name, plugin): (&str, &str)) -> Result<&FormatPlugin, Failure> {
        let key = (plugin.to_owned(), name.to_owned());
        if let Some(reader) = self.readers.get(&key) {
            return Ok(reader);
        }
        let missing = || format!("the run has no plugin `{plugin}` reading the format `{name}`");
        let reason = self.refused.get(&key).cloned().unwrap_or_else(missing);
        let message = format!("plugin `{plugin}` could not start: {reason}");
        Err(Failure::new(message).with_code(Code::V5118.to_string()))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
