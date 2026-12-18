//! The response formats the project's format plugins add (D1427, D1431), as the engine reads
//! them from `vibranium.lock` and the installed manifests: the compiler reads neither, so they
//! arrive as data in [`CompileInput::plugin_formats`](crate::CompileInput::plugin_formats).

use std::collections::BTreeMap;

use crate::TypeState;

/// Each format a plugin adds, by its name.
pub type PluginFormats = BTreeMap<String, PluginFormatInput>;

/// One format a plugin adds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_structs, reason = "compile input the engine fills field by field (D160)")]
pub struct PluginFormatInput {
    /// The ID of the plugin that adds it.
    pub plugin: String,
    /// Whether a run can use the plugin.
    pub state: TypeState,
}
