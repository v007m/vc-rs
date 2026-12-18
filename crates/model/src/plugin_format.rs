//! Plugin formats (D1430): the format plugin and format an api's `ai.format` names.

use serde::{Deserialize, Serialize};

/// The format plugin and format a [`crate::AiFormatName::Plugin`] block names (D1430): the run
/// finds the plugin's host by `plugin` and asks it to read each 2xx response as `name`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct PluginFormatRef {
    /// The plugin's ID: `geminiArray`.
    pub plugin: String,
    /// The format's name, as `ai.format` writes it: `gemini-array`.
    pub name: String,
}
