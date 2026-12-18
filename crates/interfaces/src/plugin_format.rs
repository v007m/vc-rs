//! A response format a format plugin adds (D1427): what its manifest's `formats` list says
//! about it.

/// One format a format plugin adds (D1427): the name an api's `ai.format` writes. The plugin
/// reads whole 2xx bodies only; `streams` and `converses` are reserved (D1440).
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "manifest data read by the plugins adapter and the engine; every user is in this repo (D160)"
)]
pub struct PluginFormat {
    /// The `ai.format` value an api writes, a lowercase word with dashes: `gemini-array`.
    pub name: String,
}
