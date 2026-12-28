//! The run's plugins (G8): a host for each `plugins:` item that `vibranium.lock` approves and
//! that is installed, its files checked and its process started on first use. A plugin the run
//! cannot use is named with the reason, and fails only the work that needs it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::broadcast;
use vc_adapter_plugins::StdioPluginHost;
use vc_interfaces::{INITIALIZE_DEADLINE, PluginHost, PluginKind, PluginStderr, Secrets};
use vc_model::{Program, TemplateValue};
use vc_template::{PipeRegistry, Renderer};

use crate::Engine;
use crate::plugin_intact::intact;
use crate::plugin_lock::Locked;
use crate::plugins::{self, PluginState};
use crate::restricted::Restricted;

/// Where each plugin keeps its own files, in a folder named by its id: its install folder is
/// checked against the lock, so it must not change.
/// Each folder on the way from the project root is made as the plugin starts, and a link among
/// them keeps it from starting.
const PLUGIN_DATA: &str = ".vibranium/plugin-data";

/// Where the host keeps each plugin's stderr log ([`PluginStderr::Log`]), in a folder named by
/// its id: never under [`PLUGIN_DATA`], which the plugin writes to. Each folder on the way from
/// the project root is made as the plugin starts, and refused when it is a link.
const PLUGIN_LOGS: &str = ".vibranium/plugin-logs";

/// The most lines the run's plugins can say as they start before the run hears them: two each
/// at most.
const HEARD: usize = 64;

/// The process environment variable that lets plugins run unconfined where they cannot be
/// confined, when `1` or `true` (D260). It is never read from `.env`, which the project writes.
pub const ALLOW_UNCONFINED_ENV: &str = "VC_PLUGINS_ALLOW_UNCONFINED";

/// The process environment variable that gives each plugin that many whole seconds, 1 to 300,
/// to answer `initialize` rather than [`INITIALIZE_DEADLINE`]: for a slow machine, such as a CI
/// runner (D217, D1014). Like [`ALLOW_UNCONFINED_ENV`], never read from `.env`.
pub const INITIALIZE_TIMEOUT_ENV: &str = "VC_PLUGINS_INITIALIZE_TIMEOUT";

/// The old name of [`ALLOW_UNCONFINED_ENV`], still read (D876).
const OLD_ALLOW_UNCONFINED_ENV: &str = "VIB_PLUGINS_ALLOW_UNCONFINED";

/// Why a plugin's `config` cannot read a template value.
const LITERAL_ONLY: &str = "a plugin's `config` takes literal values; the plugin reads a secret with `secrets/get`";

/// The run's plugins: a host for each one it can use, why each other one cannot be used, and
/// where they say why one starts with its stderr dropped.
#[derive(Clone)]
pub struct Hosts {
    ready: BTreeMap<String, Arc<dyn PluginHost>>,
    unusable: BTreeMap<String, String>,
    told: broadcast::Sender<String>,
}

impl Default for Hosts {
    fn default() -> Self {
        let (told, _) = broadcast::channel(HEARD);
        Self { ready: BTreeMap::new(), unusable: BTreeMap::new(), told }
    }
}

impl Hosts {
    /// The plugin `id`, when it is a `kind` plugin the run can use; otherwise why not.
    pub fn get(&self, id: &str, kind: PluginKind) -> Result<Arc<dyn PluginHost>, String> {
        if let Some(reason) = self.unusable.get(id) {
            return Err(format!("plugin `{id}`: {reason}"));
        }
        let host = self.ready.get(id).ok_or_else(|| format!("unknown plugin `{id}`"))?;
        let found = host.manifest().kind;
        if found != kind {
            return Err(format!("plugin `{id}` is {} plugin, not `{}`", a_kind(found), kind.name()));
        }
        Ok(Arc::clone(host))
    }

    /// The `kind` plugins the run can use.
    pub fn of(&self, kind: PluginKind) -> impl Iterator<Item = Arc<dyn PluginHost>> + '_ {
        self.ready.values().filter(move |host| host.manifest().kind == kind).cloned()
    }

    /// Each plugin the run cannot use, and why.
    pub fn unusable(&self) -> impl Iterator<Item = (&str, &str)> {
        self.unusable.iter().map(|(id, reason)| (id.as_str(), reason.as_str()))
    }

    /// One line for each plugin the run cannot use, and why, but for the reporter plugins in
    /// `reported`: the run's reports name each of those once, with its report not written.
    pub fn notices(&self, reported: &[String]) -> Vec<String> {
        let unusable = self.unusable.iter().filter(|(id, _)| !reported.contains(*id));
        unusable.map(|(id, reason)| format!("{}: plugin `{id}`: {reason}", vc_diagnostics::Code::V5120)).collect()
    }

    /// What the plugins say from now on as they start: a line for each whose stderr is dropped
    /// as its log cannot be made, and for each that runs unconfined (D260), and why. A plugin
    /// never started says nothing.
    pub fn heard(&self) -> broadcast::Receiver<String> {
        self.told.subscribe()
    }

    /// Ends every plugin the run started, once the run is over, and waits until each has
    /// exited or been killed ([`PluginHost::shutdown`]), so none is cut off when `vc` exits.
    pub async fn shutdown(&self) {
        let mut ending = tokio::task::JoinSet::new();
        for host in self.ready.values() {
            let host = Arc::clone(host);
            drop(ending.spawn(async move { host.shutdown().await }));
        }
        while ending.join_next().await.is_some() {}
    }

    /// Does `work`, then ends every plugin it started ([`Hosts::shutdown`]) whether it finished
    /// or stopped at an error, and gives back what it returned.
    pub async fn around<T>(&self, work: impl Future<Output = T>) -> T {
        let done = work.await;
        self.shutdown().await;
        done
    }
}

impl Engine {
    /// The hosts of `program`'s plugins, each able to read those of `secrets` that its manifest
    /// declares and the lock grants. A lock or manifest that cannot be read makes the plugins it
    /// concerns unusable, with the reason; installed files that no longer match the lock fail
    /// the plugin's first call.
    pub(crate) fn plugin_hosts(&self, program: &Program, secrets: &Secrets) -> Hosts {
        let mut hosts = Hosts::default();
        if program.config.plugins.is_empty() {
            return hosts;
        }
        let locked = self.locked().map(|(_, locked)| locked).map_err(|error| error.to_string());
        let unconfined = self.unconfined_allowed();
        let deadline = initialize_deadline(self.process().var(INITIALIZE_TIMEOUT_ENV).as_deref());
        for plugin in &program.config.plugins {
            let id = program.str(plugin.id).unwrap_or_default().to_owned();
            let host = locked
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|locked| self.host(&id, locked.iter().find(|entry| entry.id == id)))
                .and_then(|(host, approved)| Ok((host.initialize_deadline(deadline.clone()?), approved)))
                .and_then(|(host, approved)| Ok((host.config(literal(plugin.config.as_ref())?), approved)));
            match host {
                Ok((host, approved)) => {
                    let host = host.secrets(secrets).told(hosts.told.clone()).allow_unconfined(unconfined);
                    let host = intact(host, approved, &self.plugins);
                    drop(hosts.ready.insert(id, host));
                }
                Err(reason) => drop(hosts.unusable.insert(id, reason)),
            }
        }
        hosts
    }

    /// Whether the user lets plugins run unconfined where they cannot be confined (D260):
    /// [`ALLOW_UNCONFINED_ENV`] in the process environment, or `plugins.allowUnconfined: true` in
    /// the user config. Never the project's config, a profile or `.env`, so a cloned project
    /// cannot switch confinement off; a user config that cannot be read allows nothing.
    pub(crate) fn unconfined_allowed(&self) -> bool {
        let process = self.process();
        let on = |name: &str| process.var(name).is_some_and(|value| value == "1" || value == "true");
        let set = on(ALLOW_UNCONFINED_ENV) || on(OLD_ALLOW_UNCONFINED_ENV);
        set || self.user_layer(process.as_ref()).is_ok_and(|user| user.allows_unconfined_plugins())
    }

    /// The host of the installed plugin `id`, allowed what `lock` grants and keeping its own
    /// files under [`PLUGIN_DATA`], with the integrity the lock approved; otherwise why the run
    /// cannot use it.
    fn host(&self, id: &str, lock: Option<&Locked>) -> Result<(StdioPluginHost, String), String> {
        let manifest = self.installed(id).map_err(|error| error.to_string())?;
        let state = plugins::state(true, lock, manifest.as_ref());
        let (PluginState::Ready, Some(lock), Some(manifest)) = (&state, lock, manifest) else {
            return Err(state.to_string());
        };
        let host = StdioPluginHost::new(manifest, self.plugin_dir(id), lock.permissions.clone())
            .data(self.root(), Path::new(PLUGIN_DATA).join(id))
            .confined(self.root(), Arc::clone(&self.confiner));
        let host = match &self.environment {
            Some(environment) => host.environment(environment.as_ref()),
            None => host,
        };
        let logged = self.plugin_processes.stderr == PluginStderr::Log;
        let host = if logged { host.stderr_log(self.root(), Path::new(PLUGIN_LOGS).join(id)) } else { host };
        Ok((host, lock.integrity.clone()))
    }
}

impl Engine {
    /// The `PATH` a plugin's bare program name is looked for on: the engine environment's, which
    /// holds the login shell's in the desktop (D1605, D1826), else this process's.
    pub(crate) fn plugin_path(&self) -> OsString {
        let given = self.environment.as_ref().and_then(|environment| environment.var("PATH"));
        given.map_or_else(|| std::env::var_os("PATH").unwrap_or_default(), OsString::from)
    }
}

/// The time each plugin has to answer `initialize`: [`INITIALIZE_TIMEOUT_ENV`]'s `value` when
/// set, else [`INITIALIZE_DEADLINE`].
///
/// # Errors
///
/// Why a set value is refused: every plugin is unusable with it, rather than run with a guess.
fn initialize_deadline(value: Option<&str>) -> Result<Duration, String> {
    let Some(value) = value else { return Ok(INITIALIZE_DEADLINE) };
    match value.trim().parse::<u64>() {
        Ok(seconds @ 1..=300) => Ok(Duration::from_secs(seconds)),
        _ => Err(format!("{INITIALIZE_TIMEOUT_ENV} is `{value}`; set it to whole seconds from 1 to 300, or unset it")),
    }
}

/// Runs `vc` as the plugin launcher when `args` (this process's, the program first) ask it to.
///
/// It confines this process to the plugin's permissions and becomes the plugin, returning only
/// why it could not; `None` when they do not, and the program goes on as usual (D254).
pub fn launch_plugin(args: impl Iterator<Item = OsString>) -> Option<String> {
    vc_adapter_plugins::launch(args)
}

/// A plugin's `config`, which holds literal values only, so it never carries a secret the lock
/// did not grant.
pub fn literal(config: Option<&TemplateValue>) -> Result<Value, String> {
    let Some(config) = config else { return Ok(Value::Null) };
    let pipes = PipeRegistry::builtin();
    // A plugin's `config` has no `${…}` values: it answers no lookups.
    let literal = Restricted { reads: Vec::new(), only: LITERAL_ONLY };
    Renderer::new(&pipes, &literal).value(config).map_err(|error| format!("its `config`: {error}"))
}

/// The plugin `kind` with its article: "a `reporter`", "an `auth`".
pub fn a_kind(kind: PluginKind) -> String {
    vc_compiler::article(&format!("`{}`", kind.name()))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use async_trait::async_trait;
    use serde_json::Value;
    use vc_interfaces::{PluginError, PluginHost, PluginManifest};
    use vc_testkit::suite_plugin_manifest;

    use super::{Hosts, initialize_deadline};

    /// A plugin that counts the times it is ended.
    struct Ends {
        manifest: PluginManifest,
        ended: AtomicUsize,
    }

    #[async_trait]
    impl PluginHost for Ends {
        fn manifest(&self) -> &PluginManifest {
            &self.manifest
        }

        async fn call(&self, _method: &str, _params: Value, _deadline: Duration) -> Result<Value, PluginError> {
            Ok(Value::Null)
        }

        async fn shutdown(&self) {
            self.ended.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_initialize_timeout_is_whole_seconds_from_1_to_300_and_5_unset() {
        assert_eq!(initialize_deadline(None), Ok(Duration::from_secs(5)));
        assert_eq!(initialize_deadline(Some("30")), Ok(Duration::from_secs(30)));
        assert_eq!(initialize_deadline(Some("300")), Ok(Duration::from_secs(300)));
        for bad in ["0", "301", "1.5", "-3", "", "30s"] {
            let refused = initialize_deadline(Some(bad)).unwrap_err();
            let expected = format!("VC_PLUGINS_INITIALIZE_TIMEOUT is `{bad}`; set it to whole seconds from 1 to 300");
            assert!(refused.starts_with(&expected), "{refused}");
        }
    }

    #[tokio::test]
    async fn work_that_stops_at_an_error_still_ends_every_plugin() {
        let plugin = Arc::new(Ends { manifest: suite_plugin_manifest(), ended: AtomicUsize::new(0) });
        let mut hosts = Hosts::default();
        drop(hosts.ready.insert("suitePlugin".to_owned(), Arc::clone(&plugin) as Arc<dyn PluginHost>));
        let failed: Result<(), &str> = hosts.around(async { Err("the transport cannot be built") }).await;
        assert_eq!((failed, plugin.ended.load(Ordering::SeqCst)), (Err("the transport cannot be built"), 1));
        assert_eq!(hosts.around(async { 7 }).await, 7);
        assert_eq!(plugin.ended.load(Ordering::SeqCst), 2, "a run that finishes ends its plugins too");
    }

    #[test]
    fn a_plugin_is_looked_for_on_the_login_path_when_the_engine_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let login = vec![("PATH".to_owned(), "/login/bin".to_owned())];
        let engine = crate::EngineBuilder::new(dir.path().to_path_buf()).login_environment(login).build().unwrap();
        assert_eq!(engine.plugin_path(), "/login/bin");
        let plain = crate::EngineBuilder::new(dir.path().to_path_buf()).build().unwrap();
        assert_eq!(plain.plugin_path(), std::env::var_os("PATH").unwrap_or_default());
    }
}
