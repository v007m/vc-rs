//! `vc plugin add`, `list` and `remove`. A plugin is fetched into a staging folder and its
//! manifest read; once the user approves what it may reach, its `plugins:` item goes into the
//! config (through the compile guard), its permissions into `vibranium.lock`, and its files to
//! `.vibranium/plugins/<id>/`. Removing it takes all three back out.

use std::ffi::OsStr;
use std::path::PathBuf;

use vc_adapter_plugins::entry_found_on;
use vc_interfaces::{
    Fetched, LOCK_FILE, MANIFEST_FILE, PLUGINS_DIR, PluginManifest, PluginPermissions, PluginStoreError,
};
use vc_model::FileKind;
use vc_parser::{Node, write_text};

use crate::authoring::{Authoring, Opened, item, refused};
use crate::create::{DOCS, ListItem, commented_item};
use crate::edit::{Changes, FileChange, internal};
use crate::explain::did_you_mean;
use crate::plugin_lock::{self, Locked};
use crate::plugin_manifest;
pub use crate::plugin_state::{PluginState, no_entry, state};
use crate::{Engine, EngineError};

/// The sources `vc plugin add` takes, each with the help for one it cannot fetch.
const SCHEMES: [(&str, &str); 2] = [
    ("npm:", "check the package name and range, and that `npm` is on the path and can reach its registry"),
    ("path:", "check the folder: a `path:` source is a folder, from the project root, holding vibranium.plugin.yaml"),
];

/// What a plugin's manifest needs, for a refusal's help.
pub const MANIFEST_HELP: &str = "a plugin's vibranium.plugin.yaml has id, version, type, entry.command and permissions";

/// Why a source gave no offer.
pub enum Unfetched {
    /// The store could not fetch it.
    Store(PluginStoreError),
    /// What is wrong with its manifest.
    Manifest(String),
}

/// A plugin `vc plugin add` fetched, waiting for what it asks to reach to be approved.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PluginOffer {
    /// The source as given: `npm:@acme/vibranium-report@^2`.
    pub source: String,
    /// Its manifest, with the permissions it asks for.
    pub manifest: PluginManifest,
    /// What the source resolved to: `@acme/vibranium-report@2.1.0`.
    pub resolved: String,
    /// A hash of what was fetched.
    pub integrity: String,
    /// What a run will trip over unless it is fixed: its entry program cannot be found.
    pub warnings: Vec<String>,
    fetched: Fetched,
}

/// One plugin, as `vc plugin list` shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PluginListing {
    /// Its ID.
    pub id: String,
    /// Its source: the config's, else the lock's.
    pub source: String,
    /// The installed manifest; none when it is not installed here.
    pub manifest: Option<PluginManifest>,
    /// What `vibranium.lock` lets it reach; nothing when it is not approved.
    pub granted: PluginPermissions,
    /// Whether a run can use it.
    pub state: PluginState,
}

impl Engine {
    /// Fetches the plugin at `source` (`npm:<package>` or `path:<folder>`) and reads its manifest,
    /// for the user to approve with [`Engine::plugin_approve`] or turn down with
    /// [`Engine::plugin_decline`].
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] for another kind of source, one that cannot be fetched, or a
    /// manifest that is missing or wrong; nothing is left behind.
    pub fn plugin_fetch(&self, source: &str) -> Result<PluginOffer, EngineError> {
        let Some((_, help)) = SCHEMES.iter().find(|(scheme, _)| source.starts_with(scheme)) else {
            let help = "a plugin source is `npm:<package>[@<range>]` or `path:<folder>`";
            return Err(refused(format!("`{source}` is not a plugin source"), help));
        };
        self.offer(source).map_err(|unfetched| match unfetched {
            Unfetched::Store(error) => refused(error.to_string(), help),
            Unfetched::Manifest(reason) => {
                refused(format!("the {MANIFEST_FILE} of `{source}`: {reason}"), MANIFEST_HELP)
            }
        })
    }

    /// The plugin at `source` fetched and its manifest read; nothing is left behind on an error.
    pub(crate) fn offer(&self, source: &str) -> Result<PluginOffer, Unfetched> {
        let fetched = self.plugins.fetch(source).map_err(Unfetched::Store)?;
        match plugin_manifest::manifest(&fetched.manifest).and_then(|manifest| self.unclashed(manifest)) {
            Ok(manifest) => Ok(PluginOffer {
                source: source.to_owned(),
                warnings: warnings(&manifest, &fetched, &self.plugin_path()),
                manifest,
                resolved: fetched.resolved.clone(),
                integrity: fetched.integrity.clone(),
                fetched,
            }),
            Err(reason) => {
                self.plugins.discard(&fetched);
                Err(Unfetched::Manifest(reason))
            }
        }
    }

    /// `manifest`, unless another plugin in `vibranium.lock` adds one of its types (D1165),
    /// scorers (D1396) or formats (D1428). A lock that cannot be read is left to the approval, which refuses it.
    fn unclashed(&self, manifest: PluginManifest) -> Result<PluginManifest, String> {
        let locked = self.locked().map(|(_, locked)| locked).unwrap_or_default();
        crate::plugin_manifest_types::clash(&manifest.id, &manifest.types, &locked)?;
        crate::plugin_manifest_scorers::clash(&manifest.id, &manifest.scorers, &locked)?;
        crate::plugin_manifest_formats::clash(&manifest.id, &manifest.formats, &locked)?;
        Ok(manifest)
    }

    /// Drops a fetched plugin the user turned down.
    pub fn plugin_decline(&self, offer: &PluginOffer) {
        self.plugins.discard(&offer.fetched);
    }

    /// Installs an approved plugin and returns the changes to write: its `plugins:` item in the
    /// config (none when the config has it from the same source) and its entry in
    /// `vibranium.lock` with the permissions its manifest asks for. Approving it again updates
    /// the lock. On an error the fetched plugin is dropped.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when the config has the plugin from another source, the lock cannot
    /// be read, or the guard refuses the change; [`EngineError::Sources`] when it cannot be
    /// installed.
    pub fn plugin_approve(&self, offer: &PluginOffer) -> Result<Changes, EngineError> {
        let approved = self.approved(offer);
        if approved.is_err() {
            self.plugins.discard(&offer.fetched);
        }
        approved
    }

    fn approved(&self, offer: &PluginOffer) -> Result<Changes, EngineError> {
        let changes = self.approval(offer)?;
        self.install(offer)?;
        Ok(changes)
    }

    /// Moves a fetched plugin into `.vibranium/plugins/<id>/`.
    pub(crate) fn install(&self, offer: &PluginOffer) -> Result<(), EngineError> {
        self.plugins.install(&offer.fetched, &offer.manifest.id).map_err(|error| store_error(&error))
    }

    /// The changes that approve `offer`, through the guard; nothing is installed.
    pub(crate) fn approval(&self, offer: &PluginOffer) -> Result<Changes, EngineError> {
        let id = &offer.manifest.id;
        let project = self.authoring()?;
        let mut changes = Changes::default();
        if let Some(change) = config_item(&config(&project)?, offer)? {
            changes.files.push(change);
            changes.titles.push(format!("Add plugin {id} to the config"));
        }
        let mut changes = self.guarded(&project, changes)?;
        changes.files.push(self.lock_change(|plugins| plugin_lock::with(plugins, locked(offer)))?);
        changes.titles.push(format!("Approve what {id} may reach in {LOCK_FILE}"));
        Ok(changes)
    }

    /// Each plugin in the config or `vibranium.lock`, in ID order, with whether a run can use it.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when the config does not parse or the lock is not valid, and
    /// [`EngineError::Sources`] when an installed manifest cannot be read.
    pub fn plugin_list(&self) -> Result<Vec<PluginListing>, EngineError> {
        let project = self.authoring()?;
        let known = (configured(config(&project)?.document.root()), self.locked()?.1);
        let mut ids: Vec<&str> = known.0.iter().map(|(id, _)| id.as_str()).collect();
        ids.extend(known.1.iter().map(|plugin| plugin.id.as_str()));
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().map(|id| self.checked(listing(id, self.installed(id)?, &known), &known.1)).collect()
    }

    /// `listing`, with the state a run finds when it starts a ready plugin.
    fn checked(&self, mut listing: PluginListing, locked: &[Locked]) -> Result<PluginListing, EngineError> {
        if let Some(state) = self.unusable(&listing, locked)? {
            listing.state = state;
        }
        Ok(listing)
    }

    /// Why a run cannot start the ready plugin `listing` after all: its installed files changed
    /// since `locked` approved them (V5118), or its entry program cannot be found.
    fn unusable(&self, listing: &PluginListing, locked: &[Locked]) -> Result<Option<PluginState>, EngineError> {
        let (PluginState::Ready, Some(manifest)) = (&listing.state, &listing.manifest) else { return Ok(None) };
        let Some(lock) = locked.iter().find(|plugin| plugin.id == listing.id) else { return Ok(None) };
        let unchanged = crate::plugin_intact::unchanged(self.plugins.as_ref(), &listing.id, &lock.integrity);
        if !unchanged.map_err(|error| store_error(&error))? {
            return Ok(Some(PluginState::Changed));
        }
        Ok((!entry_found_on(manifest, &self.plugin_dir(&listing.id), &self.plugin_path()))
            .then(|| PluginState::NoEntry(manifest.command.clone())))
    }

    /// The folder the plugin `id` is installed in, `.vibranium/plugins/<id>` under the root, with
    /// the platform's separators ([`crate::paths::under`]).
    pub(crate) fn plugin_dir(&self, id: &str) -> PathBuf {
        crate::paths::under(self.root(), PLUGINS_DIR).join(id)
    }

    /// The installed manifest of `id`; none when it is not installed or does not parse.
    pub(crate) fn installed(&self, id: &str) -> Result<Option<PluginManifest>, EngineError> {
        let text = self.plugins.manifest(id).map_err(|error| store_error(&error))?;
        Ok(text.and_then(|text| plugin_manifest::manifest(&text).ok()))
    }

    /// Takes the plugin `id` out of the config (through the guard) and `vibranium.lock`, and
    /// uninstalls it; returns the changes to write.
    ///
    /// # Errors
    ///
    /// [`EngineError::Edit`] when neither has it (with the close ones), the lock is not valid, or
    /// the guard refuses the change (an auth still uses it); [`EngineError::Sources`] when its
    /// folder cannot be removed.
    pub fn plugin_remove(&self, id: &str) -> Result<Changes, EngineError> {
        let changes = self.removal(id)?;
        self.uninstall(id)?;
        Ok(changes)
    }

    /// Removes `.vibranium/plugins/<id>/`.
    pub(crate) fn uninstall(&self, id: &str) -> Result<(), EngineError> {
        self.plugins.uninstall(id).map_err(|error| store_error(&error))
    }

    /// The changes that take the plugin `id` out of the config and the lock; nothing is uninstalled.
    pub(crate) fn removal(&self, id: &str) -> Result<Changes, EngineError> {
        let project = self.authoring()?;
        let opened = config(&project)?;
        let (_, locked) = self.locked()?;
        let in_config = item(opened.document.root(), "plugins", id);
        let in_lock = locked.iter().any(|plugin| plugin.id == id);
        if in_config.is_none() && !in_lock {
            let known = configured(opened.document.root()).into_iter().map(|(id, _)| id);
            return Err(unknown(id, &known.chain(locked.into_iter().map(|plugin| plugin.id)).collect::<Vec<_>>()));
        }
        let mut changes = Changes::default();
        if let Some(node) = in_config {
            changes.files.push(
                opened.change(&[opened.document.remove(removed(opened.document.root(), node)).map_err(internal)?])?,
            );
            changes.titles.push(format!("Remove plugin {id} from the config"));
        }
        let mut changes = self.guarded(&project, changes)?;
        if in_lock {
            changes.files.push(self.lock_change(|plugins| plugins.into_iter().filter(|old| old.id != id).collect())?);
            changes.titles.push(format!("Drop what {id} may reach from {LOCK_FILE}"));
        }
        Ok(changes)
    }

    /// The lock's text, if there is one, and its plugins.
    pub(crate) fn locked(&self) -> Result<Lock, EngineError> {
        let text = self.plugins.lock().map_err(|error| store_error(&error))?;
        let plugins = text.as_deref().map(plugin_lock::read).transpose().map_err(|reason| {
            refused(format!("{LOCK_FILE}: {reason}"), "fix it, or remove it and add the plugins again")
        })?;
        Ok((text, plugins.unwrap_or_default()))
    }

    /// The change that writes the lock with `change` made to its plugins.
    fn lock_change(&self, change: impl FnOnce(Vec<Locked>) -> Vec<Locked>) -> Result<FileChange, EngineError> {
        let (before, plugins) = self.locked()?;
        let after = plugin_lock::render(&change(plugins));
        Ok(FileChange { path: LOCK_FILE.to_owned(), before, after, moved_from: None })
    }
}

/// The project's config, opened for editing.
pub fn config(project: &Authoring) -> Result<Opened<'_>, EngineError> {
    let config = project.entries().find(|(_, found)| found.kind() == Some(FileKind::Config));
    Authoring::open(config.ok_or_else(|| internal("a project without its config"))?)
}

/// The config's new `plugins:` item for `offer`; none when it has the plugin from the same source.
fn config_item(opened: &Opened<'_>, offer: &PluginOffer) -> Result<Option<FileChange>, EngineError> {
    let id = &offer.manifest.id;
    if let Some(existing) = item(opened.document.root(), "plugins", id) {
        let source = existing.get("source").and_then(Node::as_str).unwrap_or_default();
        if source == offer.source {
            return Ok(None);
        }
        let help = format!("`vc plugin remove {id}` first to take it from `{}` instead", offer.source);
        return Err(refused(format!("the config has the plugin `{id}` from `{source}` already"), &help));
    }
    let yaml = format!("id: {id}\nsource: {}", write_text(&offer.source, false));
    let comment = format!("# {id} · {} plugin · keys: {DOCS}config/plugins/", offer.manifest.kind.name());
    let (change, _) = commented_item(opened, &ListItem { list: "plugins", yaml: &yaml, comment: &comment })?;
    Ok(Some(change))
}

/// Each `plugins:` item of the config: its ID and source.
fn configured(root: &Node) -> Vec<(String, String)> {
    let items = root.get("plugins").map(Node::items).unwrap_or_default();
    let source = |item: &Node| item.get("source").and_then(Node::as_str).unwrap_or_default().to_owned();
    items.iter().filter_map(|item| Some((item.get("id")?.as_str()?.to_owned(), source(item)))).collect()
}

/// `vibranium.lock`'s text, if there is one, and its plugins.
pub type Lock = (Option<String>, Vec<Locked>);

/// The config's plugins (ID and source) and the lock's.
type Known = (Vec<(String, String)>, Vec<Locked>);

/// How `vc plugin list` shows the plugin `id`.
fn listing(id: &str, manifest: Option<PluginManifest>, (configured, locked): &Known) -> PluginListing {
    let source = configured.iter().find(|(found, _)| found == id).map(|(_, source)| source.clone());
    let lock = locked.iter().find(|plugin| plugin.id == id);
    PluginListing {
        id: id.to_owned(),
        state: state(source.is_some(), lock, manifest.as_ref()),
        source: source.or_else(|| lock.map(|plugin| plugin.source.clone())).unwrap_or_default(),
        granted: lock.map(|plugin| plugin.permissions.clone()).unwrap_or_default(),
        manifest,
    }
}

/// What a run will trip over in a fetched plugin: an entry program that cannot be found on
/// `path`, the `PATH` it would start with.
fn warnings(manifest: &PluginManifest, fetched: &Fetched, path: &OsStr) -> Vec<String> {
    if entry_found_on(manifest, &fetched.staged, path) { Vec::new() } else { vec![no_entry(&manifest.command)] }
}

/// What removing the plugin `item` takes out of the config: the item, or the whole `plugins:`
/// key when it is the last.
fn removed<'n>(root: &'n Node, item: &'n Node) -> &'n Node {
    root.get("plugins").filter(|list| list.items().len() == 1).unwrap_or(item)
}

/// The lock entry for an approved offer.
fn locked(offer: &PluginOffer) -> Locked {
    Locked {
        id: offer.manifest.id.clone(),
        source: offer.source.clone(),
        resolved: offer.resolved.clone(),
        integrity: offer.integrity.clone(),
        types: offer.manifest.types.iter().map(|plugin_type| plugin_type.name.clone()).collect(),
        scorers: offer.manifest.scorers.iter().map(|scorer| scorer.name.clone()).collect(),
        formats: offer.manifest.formats.iter().map(|format| format.name.clone()).collect(),
        permissions: offer.manifest.permissions.clone(),
    }
}

/// The refusal for an ID no plugin has, with the close ones in `known`.
fn unknown(id: &str, known: &[String]) -> EngineError {
    let near = vc_planner::closest(id, known.iter().map(String::as_str));
    let help = did_you_mean(&near).unwrap_or_else(|| "`vc plugin list` lists them".to_owned());
    refused(format!("unknown plugin `{id}`"), &help)
}

pub fn store_error(error: &PluginStoreError) -> EngineError {
    EngineError::Sources { reason: error.to_string() }
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
