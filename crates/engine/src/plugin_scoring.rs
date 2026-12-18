//! The scorers a run's scorer plugins answer (D1407): each scorer `vibranium.lock` records, with
//! its plugin's host, the scorer as the installed manifest declares it, the integrity the lock
//! approved, and whether its inputs skip `redact.rules`, which needs both the manifest and the
//! lock to say `redacted: false` (D1401). A scorer whose plugin the run cannot use is kept with
//! the reason, so its scores are `error` naming it (D1404).

use std::sync::Arc;

use vc_executor::{PluginScorers, ScorerPlugin};
use vc_interfaces::{PluginHost, PluginKind};

use crate::Engine;
use crate::plugin_hosts::Hosts;
use crate::plugin_lock::Locked;
use crate::plugin_lock_view::UNLISTED;

/// Why a scorer the lock records is not in its installed plugin's manifest.
const UNDECLARED: &str = "its installed manifest does not list the scorer; `vc plugin add` it again";

impl Engine {
    /// The scorers the locked plugins add, answered by `plugins`, the run's hosts; none when the
    /// lock cannot be read, which `vc check` reports (V5120).
    pub(crate) fn plugin_scorers(&self, plugins: &Hosts) -> PluginScorers {
        let Ok((_, locked)) = self.locked() else { return PluginScorers::new() };
        locked.iter().fold(PluginScorers::new(), |scorers, entry| added(scorers, entry, plugins))
    }
}

/// `scorers` and those `entry` records, answered by its plugin's host among `plugins`.
fn added(scorers: PluginScorers, entry: &Locked, plugins: &Hosts) -> PluginScorers {
    match locked_host(plugins, (entry, PluginKind::Scorer)) {
        Ok(host) => entry.scorers.iter().fold(scorers, |scorers, name| answered(scorers, (entry, &host), name)),
        Err(why) => entry.scorers.iter().fold(scorers, |scorers, name| scorers.unusable(name, (&entry.id, why))),
    }
}

/// The `kind` plugin `entry` locks, among the run's `plugins`; why the run cannot use it when
/// it cannot (not started, or not listed in `plugins:`).
pub fn locked_host<'h>(
    plugins: &'h Hosts,
    (entry, kind): (&Locked, PluginKind),
) -> Result<Arc<dyn PluginHost>, &'h str> {
    if let Some(host) = plugins.of(kind).find(|host| host.manifest().id == entry.id) {
        return Ok(host);
    }
    let unusable = plugins.unusable().find(|(id, _)| *id == entry.id);
    Err(unusable.map_or(UNLISTED, |(_, reason)| reason))
}

/// `scorers` and the scorer `name`, which `host`, the plugin of `entry`, answers.
fn answered(scorers: PluginScorers, (entry, host): (&Locked, &Arc<dyn PluginHost>), name: &str) -> PluginScorers {
    let manifest = host.manifest();
    let Some(decl) = manifest.scorers.iter().find(|declared| declared.name == name) else {
        return scorers.unusable(name, (&entry.id, UNDECLARED));
    };
    let redacted = manifest.permissions.redacted || entry.permissions.redacted;
    let scorer = ScorerPlugin::new(Arc::clone(host), decl.clone(), entry.integrity.clone()).redacted(redacted);
    scorers.with(scorer)
}
