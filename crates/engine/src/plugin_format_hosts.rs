//! The formats a run's format plugins read (D1432, D1436): each format `vibranium.lock` records,
//! with its plugin's host, the integrity the lock approved, and whether what it is sent skips
//! `redact.rules`, which needs both the manifest and the lock to say `redacted: false` (D1434).
//! A format whose plugin the run cannot use is kept with the reason, so a call reading with it
//! fails with V5118 before it is sent.

use std::sync::Arc;

use vc_executor::{FormatPlugin, PluginFormats};
use vc_interfaces::{PluginHost, PluginKind};

use crate::Engine;
use crate::plugin_hosts::Hosts;
use crate::plugin_lock::Locked;
use crate::plugin_scoring::locked_host;

const UNDECLARED: &str = "its installed manifest does not list the format; `vc plugin add` it again";

impl Engine {
    /// The format plugins among `plugins` that read the formats the lock records.
    pub(crate) fn plugin_format_readers(&self, plugins: &Hosts) -> PluginFormats {
        let Ok((_, locked)) = self.locked() else { return PluginFormats::new() };
        locked.iter().fold(PluginFormats::new(), |formats, entry| added(formats, entry, plugins))
    }
}

/// `formats` and the formats `entry` locks, read by its host or kept with why they cannot be.
fn added(formats: PluginFormats, entry: &Locked, plugins: &Hosts) -> PluginFormats {
    match locked_host(plugins, (entry, PluginKind::Format)) {
        Ok(host) => entry.formats.iter().fold(formats, |formats, name| read(formats, (entry, &host), name)),
        Err(why) => entry.formats.iter().fold(formats, |formats, name| formats.unusable(name, (&entry.id, why))),
    }
}

/// `formats` and `name`, read by `host` when its installed manifest lists it.
fn read(formats: PluginFormats, (entry, host): (&Locked, &Arc<dyn PluginHost>), name: &str) -> PluginFormats {
    let manifest = host.manifest();
    if !manifest.formats.iter().any(|declared| declared.name == name) {
        return formats.unusable(name, (&entry.id, UNDECLARED));
    }
    let redacted = manifest.permissions.redacted || entry.permissions.redacted;
    formats.with(name, FormatPlugin::new(Arc::clone(host), entry.integrity.clone()).redacted(redacted))
}
