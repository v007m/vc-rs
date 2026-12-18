//! The api types the project's plugins add, as the compiler takes them (D1165): each type
//! `vibranium.lock` records, with the schema its installed manifest gives, the secrets the lock
//! grants its plugin (D1164) and whether a run can use that plugin.

use vc_compiler::{PluginTypeInput, PluginTypes};
use vc_model::SourceFile;

use crate::Engine;
use crate::plugin_lock_view::LockedView;

impl Engine {
    /// The api types each plugin in `vibranium.lock` adds, for a compile of `files`, whose
    /// config says which plugins are listed. None when the lock cannot be read: `vc check`
    /// reports that at each `plugins` item (V5120).
    pub(crate) fn plugin_types(&self, files: &[SourceFile]) -> PluginTypes {
        self.lock_view(files).iter().flat_map(added).collect()
    }
}

/// The types the locked plugin in `view` adds, each with its schema from the installed manifest.
fn added(view: &LockedView) -> Vec<(String, PluginTypeInput)> {
    let LockedView { entry, manifest, state } = view;
    let schema = |name: &str| Some(manifest.as_ref()?.types.iter().find(|added| added.name == name)?.schema.clone());
    let input = |name: &String| PluginTypeInput {
        plugin: entry.id.clone(),
        schema: schema(name),
        state: state.clone(),
        secrets: entry.permissions.secrets.clone(),
    };
    entry.types.iter().map(|name| (name.clone(), input(name))).collect()
}

#[cfg(test)]
#[path = "plugin_types_tests.rs"]
mod tests;
