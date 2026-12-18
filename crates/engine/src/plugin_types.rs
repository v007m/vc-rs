//! The api types the project's plugins add, as the compiler takes them (D1165): each type
//! `vibranium.lock` records, with the schema its installed manifest gives, the secrets the lock
//! grants its plugin (D1164) and whether a run can use that plugin.

use vc_compiler::{PluginTypeInput, PluginTypes};

use crate::plugin_lock_view::LockedView;

/// The api types the locked plugins in `views` add.
pub fn added(views: &[LockedView]) -> PluginTypes {
    views.iter().flat_map(types).collect()
}

/// The types the locked plugin in `view` adds, each with its schema from the installed manifest.
fn types(view: &LockedView) -> Vec<(String, PluginTypeInput)> {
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
