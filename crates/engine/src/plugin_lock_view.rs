//! `vibranium.lock` as a compile reads it: each locked plugin with its installed manifest, if
//! any, and whether a run can use it. What each plugin adds to the compile (api types, D1165,
//! scorers, D1399, and response formats, D1431) is read from this view.

use vc_compiler::{PluginFormats, PluginScorers, PluginTypes, TypeState};
use vc_interfaces::PluginManifest;
use vc_model::{FileKind, SourceFile, SourceFileId};
use vc_parser::{Node, Syntax};

use crate::Engine;
use crate::plugin_lock::Locked;
use crate::plugins::{self, PluginState};
use crate::{plugin_formats, plugin_scorers, plugin_types};

/// Why a run cannot use a plugin `vibranium.lock` approves and `plugins:` does not list.
pub const UNLISTED: &str = "not listed in `plugins:` in vibranium.config.yaml";

/// One locked plugin, as a compile sees it.
pub struct LockedView {
    /// Its entry in `vibranium.lock`.
    pub entry: Locked,
    /// Its installed manifest; none when it is not installed or does not parse.
    pub manifest: Option<PluginManifest>,
    /// Whether a run can use it.
    pub state: TypeState,
}

/// What the plugins in `vibranium.lock` add to a compile.
pub struct Added {
    /// The api types executor plugins add (D1165).
    pub types: PluginTypes,
    /// The scorers scorer plugins add (D1399).
    pub scorers: PluginScorers,
    /// The response formats format plugins add (D1431).
    pub formats: PluginFormats,
}

impl Engine {
    /// The api types, scorers and response formats the plugins in `vibranium.lock` add, for a
    /// compile of `files`; a notice for each scorer or format a hand-edited lock gives a
    /// built-in's name goes to `notices`. None when the lock cannot be read: `vc check` reports
    /// that at each `plugins` item (V5120).
    pub(crate) fn plugins_added(&self, files: &[SourceFile], notices: &mut Vec<String>) -> Added {
        let views = self.lock_view(files);
        let (types, scorers) = (plugin_types::added(&views), plugin_scorers::added(&views, notices));
        Added { types, scorers, formats: plugin_formats::added(&views, notices) }
    }

    /// Each plugin in `vibranium.lock`, for a compile of `files`, whose config says which
    /// plugins are listed. None when the lock cannot be read: `vc check` reports that at each
    /// `plugins` item (V5120).
    fn lock_view(&self, files: &[SourceFile]) -> Vec<LockedView> {
        let Ok((_, locked)) = self.locked() else { return Vec::new() };
        let listed = listed(files);
        let view = |entry: Locked| {
            let manifest = self.installed(&entry.id).ok().flatten();
            let state = type_state(plugins::state(listed.contains(&entry.id), Some(&entry), manifest.as_ref()));
            LockedView { entry, manifest, state }
        };
        locked.into_iter().map(view).collect()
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

/// A plugin's state as the compiler reads it.
fn type_state(state: PluginState) -> TypeState {
    match state {
        PluginState::Ready => TypeState::Ready,
        PluginState::NotInstalled => TypeState::NotInstalled,
        PluginState::NotInConfig => TypeState::NotAllowed(UNLISTED.to_owned()),
        other => TypeState::NotAllowed(other.to_string()),
    }
}
