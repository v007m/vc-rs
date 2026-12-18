//! The scorers the project's scorer plugins add (D1395, D1399), as the engine reads them from
//! `vibranium.lock` and the installed manifests: the compiler reads neither, so they arrive as
//! data in [`CompileInput::plugin_scorers`](crate::CompileInput::plugin_scorers).

use std::collections::BTreeMap;

use serde_json::Value;
use vc_model::PluginScorerOf;

use crate::TypeState;

/// Each scorer a plugin adds, by its name.
pub type PluginScorers = BTreeMap<String, PluginScorerInput>;

/// One scorer a plugin adds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_structs, reason = "compile input the engine fills field by field (D160)")]
pub struct PluginScorerInput {
    /// The ID of the plugin that adds it.
    pub plugin: String,
    /// The JSON Schema its entry's own keys must fit, from the installed manifest; `None` when
    /// the plugin is not installed.
    pub schema: Option<Value>,
    /// The kind of value it scores, from the installed manifest, else the lock's default: text.
    pub of: PluginScorerOf,
    /// Whether a run can use the plugin; only a ready one's entries are held to its schema.
    pub state: TypeState,
}
