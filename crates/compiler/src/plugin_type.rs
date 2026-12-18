//! The api types the project's plugins add (D1165), as the engine reads them from
//! `vibranium.lock` and the installed manifests: the compiler reads neither, so they arrive as
//! data in [`CompileInput::plugin_types`](crate::CompileInput::plugin_types).

use std::collections::BTreeMap;

use serde_json::Value;

/// Each api type a plugin adds, by its name.
pub type PluginTypes = BTreeMap<String, PluginTypeInput>;

/// One api type a plugin adds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_structs, reason = "compile input the engine fills field by field (D160)")]
pub struct PluginTypeInput {
    /// The ID of the plugin that adds it.
    pub plugin: String,
    /// The JSON Schema its block must fit, from the installed manifest; `None` when the plugin
    /// is not installed.
    pub schema: Option<Value>,
    /// Whether a run can use the plugin.
    pub state: TypeState,
    /// The secrets `vibranium.lock` grants the plugin; a `${secret.X}` in the block names one
    /// (D1164).
    pub secrets: Vec<String>,
}

/// Whether a run can use the plugin that adds a type. Only a ready one's block is checked
/// against its schema; the others go unchecked, and a run fails their calls (V5118).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypeState {
    /// Installed, approved and listed in `plugins:`.
    Ready,
    /// Approved in `vibranium.lock`, but not installed under `.vibranium/`.
    NotInstalled,
    /// Installed or approved, but a run refuses it, for the reason given.
    NotAllowed(String),
}

impl TypeState {
    /// The state in a word or a reason, for the link memo and the V5120 warning.
    #[must_use]
    pub fn reason(&self) -> &str {
        match self {
            Self::Ready => "ready",
            Self::NotInstalled => "not installed",
            Self::NotAllowed(reason) => reason,
        }
    }
}
