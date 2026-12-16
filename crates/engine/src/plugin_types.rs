//! The api types the project's plugins add, as the compiler takes them (D1165): each type
//! `vibranium.lock` records, with the schema its installed manifest gives, the secrets the lock
//! grants its plugin (D1164) and whether a run can use that plugin.

use vc_compiler::{PluginTypeInput, PluginTypes, TypeState};
use vc_interfaces::PluginManifest;
use vc_model::{FileKind, SourceFile, SourceFileId};
use vc_parser::{Node, Syntax};

use crate::Engine;
use crate::plugin_lock::Locked;
use crate::plugins::{self, PluginState};

/// Why a run cannot use a plugin `vibranium.lock` approves and `plugins:` does not list.
const UNLISTED: &str = "not listed in `plugins:` in vibranium.config.yaml";

impl Engine {
    /// The api types each plugin in `vibranium.lock` adds, for a compile of `files`, whose
    /// config says which plugins are listed. None when the lock cannot be read: `vc check`
    /// reports that at each `plugins` item (V5120).
    pub(crate) fn plugin_types(&self, files: &[SourceFile]) -> PluginTypes {
        let Ok((_, locked)) = self.locked() else { return PluginTypes::new() };
        let listed = listed(files);
        let adding = locked.iter().filter(|entry| !entry.types.is_empty());
        let mut types = PluginTypes::new();
        for entry in adding {
            let manifest = self.installed(&entry.id).ok().flatten();
            types.extend(added(entry, manifest.as_ref(), listed.contains(&entry.id)));
        }
        types
    }
}

/// The IDs the config's `plugins` lists; none when it does not parse, which the compile reports.
fn listed(files: &[SourceFile]) -> Vec<String> {
    let Some(config) = files.iter().find(|file| file.kind() == Some(FileKind::Config)) else { return Vec::new() };
    let parsed = vc_parser::parse(SourceFileId::new(0), Syntax::of(&config.path), &config.text).0;
    let Some(root) = parsed else { return Vec::new() };
    let items = root.get("plugins").map(Node::items).unwrap_or_default();
    items.iter().filter_map(|item| item.get("id")?.as_str().map(str::to_owned)).collect()
}

/// The types the locked plugin `entry` adds, each with its schema from the installed
/// `manifest`; `configured` says whether `plugins` lists it.
fn added(entry: &Locked, manifest: Option<&PluginManifest>, configured: bool) -> Vec<(String, PluginTypeInput)> {
    let state = type_state(plugins::state(configured, Some(entry), manifest));
    let schema = |name: &str| Some(manifest?.types.iter().find(|added| added.name == name)?.schema.clone());
    let input = |name: &String| PluginTypeInput {
        plugin: entry.id.clone(),
        schema: schema(name),
        state: state.clone(),
        secrets: entry.permissions.secrets.clone(),
    };
    entry.types.iter().map(|name| (name.clone(), input(name))).collect()
}

/// A plugin's state as the compiler reads it for the types it adds.
fn type_state(state: PluginState) -> TypeState {
    match state {
        PluginState::Ready => TypeState::Ready,
        PluginState::NotInstalled => TypeState::NotInstalled,
        PluginState::NotInConfig => TypeState::NotAllowed(UNLISTED.to_owned()),
        other => TypeState::NotAllowed(other.to_string()),
    }
}

#[cfg(test)]
#[path = "plugin_types_tests.rs"]
mod tests;
