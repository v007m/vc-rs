use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vc_adapter_http::HttpListener;
use vc_adapter_plugins::{Confiner, FsPluginStore};
use vc_adapter_system::{
    FsCompileCache, GitVcs, NotifyWatcher, ProcessRunner, SystemClock, SystemEnvironment, SystemHostProbe, UserData,
};
use vc_interfaces::{
    AgentActionLog, Approvals, AuthProvider, Browser, CacheStore, Clock, CommandRunner, CompileCacheStore, Environment,
    FileWatcher, HistoryReader, HistoryWriter, HookRunner, HostProbe, HttpListen, Keychain, NotifierFactory,
    PluginStderr, PluginStore, SourceProvider, SourceWriter, StreamTransport, Transport, TransportFactory, Vcs,
};

use crate::builder_ports::{os_keychain, scratchpad_sources, source_ports, transports};
use crate::{Engine, EngineError};

/// Puts an [`Engine`] together: the composition root, and the only place that names the
/// concrete adapters. Any port not given is filled with the system adapter for the root.
pub struct EngineBuilder {
    root: PathBuf,
    sources: Option<Arc<dyn SourceProvider>>,
    writer: Option<Arc<dyn SourceWriter>>,
    compile_cache: Option<Arc<dyn CompileCacheStore>>,
    clock: Option<Arc<dyn Clock>>,
    environment: Option<Arc<dyn Environment>>,
    transport: Option<Arc<dyn Transport>>,
    transport_factory: Option<Arc<dyn TransportFactory>>,
    streams: Option<Arc<dyn StreamTransport>>,
    vcs: Option<Arc<dyn Vcs>>,
    commands: Option<Arc<dyn CommandRunner>>,
    hooks: Option<Arc<dyn HookRunner>>,
    user_config: Option<PathBuf>,
    history: Option<HistoryPorts>,
    approvals: Option<ApprovalPorts>,
    keychain: Option<Arc<dyn Keychain>>,
    cache: Option<Arc<dyn CacheStore>>,
    watcher: Option<Arc<dyn FileWatcher>>,
    auth: Option<Arc<dyn AuthProvider>>,
    browser: Option<Arc<dyn Browser>>,
    device_sign_in: bool,
    notifiers: Option<Arc<dyn NotifierFactory>>,
    plugins: Option<Arc<dyn PluginStore>>,
    plugin_processes: PluginProcesses,
    host: Option<Arc<dyn HostProbe>>,
    listener: Option<Arc<dyn HttpListen>>,
    scratchpad: bool,
}

/// How the engine starts plugin processes: where their stderr goes, and the program that confines
/// them on Linux (`vc` itself, run as the plugin launcher), if any.
pub struct PluginProcesses {
    pub stderr: PluginStderr,
    pub launcher: Option<PathBuf>,
}

/// The history's writer and reader, given together.
type HistoryPorts = (Arc<dyn HistoryWriter>, Arc<dyn HistoryReader>);

/// The approval queue and the agent call log, given together.
pub type ApprovalPorts = (Arc<dyn Approvals>, Arc<dyn AgentActionLog>);

impl EngineBuilder {
    /// A builder for the project whose root is `root`.
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self {
            root,
            sources: None,
            writer: None,
            compile_cache: None,
            clock: None,
            environment: None,
            transport: None,
            transport_factory: None,
            streams: None,
            vcs: None,
            commands: None,
            hooks: None,
            user_config: None,
            history: None,
            approvals: None,
            keychain: None,
            cache: None,
            watcher: None,
            auth: None,
            browser: None,
            device_sign_in: false,
            notifiers: None,
            plugins: None,
            plugin_processes: PluginProcesses { stderr: PluginStderr::Inherit, launcher: None },
            host: None,
            listener: None,
            scratchpad: false,
        }
    }

    /// A builder for the nearest project at or above `start`: the first folder holding a
    /// `vibranium.config.yaml`.
    ///
    /// # Errors
    ///
    /// [`EngineError::NoProject`] when there is none.
    pub fn for_project(start: &Path) -> Result<Self, EngineError> {
        vc_adapter_system::find_project_root(start).map(Self::new).ok_or_else(|| EngineError::NoProject {
            start: start.display().to_string(),
            yml: vc_adapter_system::has_yml_config(start),
        })
    }

    /// A builder rooted at the Scratch Pad in the user data folder (D1681, D1682), made and seeded
    /// when missing; the Client's place when no project is open.
    ///
    /// # Errors
    ///
    /// [`EngineError::Setting`] when no user data folder is known (`HOME`, or `APPDATA` on
    /// Windows, is unset); [`EngineError::Sources`] when it cannot be made.
    pub fn scratchpad() -> Result<Self, EngineError> {
        let data = UserData::default_path(&SystemEnvironment::capture()).ok_or_else(|| EngineError::Setting {
            origin: "Scratch Pad".to_owned(),
            reason: "no user data folder: HOME (APPDATA on Windows) is not set".to_owned(),
            help: Some("set HOME, or open a project with `--project <folder>`".to_owned()),
        })?;
        Self::scratchpad_at(&data)
    }

    /// [`EngineBuilder::scratchpad`] in the data folder `data` (tests and launchers that know it).
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] when the Scratch Pad cannot be made.
    pub fn scratchpad_at(data: &Path) -> Result<Self, EngineError> {
        let folder = UserData::scratchpad(data).map_err(|error| EngineError::Sources {
            reason: format!("the Scratch Pad in {}: {error}", data.display()),
        })?;
        Ok(Self { scratchpad: true, ..Self::new(folder) })
    }

    /// Reads definition files from `sources` instead of the project folder.
    #[must_use]
    pub fn sources(mut self, sources: Arc<dyn SourceProvider>) -> Self {
        self.sources = Some(sources);
        self
    }

    /// Writes the definition files authoring commands change with `writer` instead of into the
    /// project folder.
    #[must_use]
    pub fn writer(mut self, writer: Arc<dyn SourceWriter>) -> Self {
        self.writer = Some(writer);
        self
    }

    /// Keeps the compile cache in `store` instead of `.vibranium/cache/compile.bin`.
    #[must_use]
    pub fn compile_cache(mut self, store: Arc<dyn CompileCacheStore>) -> Self {
        self.compile_cache = Some(store);
        self
    }

    /// Takes today's date, and the time each JWT is issued at, from `clock` instead of the system
    /// clock.
    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// Reads `${env.X}`, the `VIB_*` settings and the user config's folder from `environment`
    /// instead of the process environment; the project's `.env` file still fills what it does
    /// not set.
    #[must_use]
    pub fn environment(mut self, environment: Arc<dyn Environment>) -> Self {
        self.environment = Some(environment);
        self
    }

    /// Sends requests through `transport` instead of HTTP; `http.tls`'s material is still read
    /// and checked (V5125, V5126) before a run starts.
    #[must_use]
    pub fn transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Asks `vcs` which files changed (`--changed`) instead of git.
    #[must_use]
    pub fn vcs(mut self, vcs: Arc<dyn Vcs>) -> Self {
        self.vcs = Some(vcs);
        self
    }

    /// Runs `command:` actions with `commands` instead of the system shell.
    #[must_use]
    pub fn commands(mut self, commands: Arc<dyn CommandRunner>) -> Self {
        self.commands = Some(commands);
        self
    }

    /// Runs hooks with `hooks` instead of `QuickJS`.
    #[must_use]
    pub fn hooks(mut self, hooks: Arc<dyn HookRunner>) -> Self {
        self.hooks = Some(hooks);
        self
    }

    /// Reads the user config from `path` instead of `~/.config/vibranium/config.yaml`.
    #[must_use]
    pub fn user_config(mut self, path: PathBuf) -> Self {
        self.user_config = Some(path);
        self
    }

    /// Keeps the run history in `writer` and reads it from `reader` instead of
    /// `.vibranium/history.db`.
    #[must_use]
    pub fn history(mut self, writer: Arc<dyn HistoryWriter>, reader: Arc<dyn HistoryReader>) -> Self {
        self.history = Some((writer, reader));
        self
    }

    /// Keeps the agent approval queue in `queue` and logs agent calls to, and reads them back
    /// from, `log` instead of `.vibranium/history.db` (D195).
    #[must_use]
    pub fn approvals(mut self, queue: Arc<dyn Approvals>, log: Arc<dyn AgentActionLog>) -> Self {
        self.approvals = Some((queue, log));
        self
    }

    /// Keeps the cross-run cache's key in `keychain` instead of the OS keychain.
    #[must_use]
    pub fn keychain(mut self, keychain: Arc<dyn Keychain>) -> Self {
        self.keychain = Some(keychain);
        self
    }

    /// Keeps the cross-run cache in `store` instead of `.vibranium/cache.db`, with no key.
    #[must_use]
    pub fn cache(mut self, store: Arc<dyn CacheStore>) -> Self {
        self.cache = Some(store);
        self
    }

    /// Learns which files were saved from `watcher` instead of the OS's file events
    /// (`vc watch`).
    #[must_use]
    pub fn watcher(mut self, watcher: Arc<dyn FileWatcher>) -> Self {
        self.watcher = Some(watcher);
        self
    }

    /// Builds each run's transport from its `http.tls` with `factory` instead of the HTTP
    /// adapter's (D399); it wins over [`EngineBuilder::transport`].
    #[must_use]
    pub fn transport_factory(mut self, factory: Arc<dyn TransportFactory>) -> Self {
        self.transport_factory = Some(factory);
        self
    }

    /// Opens `sse` and `websocket` streams through `streams`; without it they open through the
    /// transport factory's stream port (D428), and with neither a stream call fails with a
    /// plain message and sends nothing.
    #[must_use]
    pub fn stream_transport(mut self, streams: Arc<dyn StreamTransport>) -> Self {
        self.streams = Some(streams);
        self
    }

    /// Obtains credentials through `auth` instead of the standard auth types (D106).
    #[must_use]
    pub fn auth(mut self, auth: Arc<dyn AuthProvider>) -> Self {
        self.auth = Some(auth);
        self
    }

    /// Opens the `oauth2AuthorizationCode` sign-in page with `browser` instead of the system
    /// browser.
    #[must_use]
    pub fn browser(mut self, browser: Arc<dyn Browser>) -> Self {
        self.browser = Some(browser);
        self
    }

    /// Lets an `oauth2DeviceCode` sign-in show its code on stderr and wait for the person to
    /// enter it. Off by default: a host only sets it for a person at a terminal (D1541).
    #[must_use]
    pub const fn device_sign_in(mut self, on: bool) -> Self {
        self.device_sign_in = on;
        self
    }

    /// Sends the `alerts` notices through `notifiers` instead of the standard channels.
    #[must_use]
    pub fn notifiers(mut self, notifiers: Arc<dyn NotifierFactory>) -> Self {
        self.notifiers = Some(notifiers);
        self
    }

    /// Keeps plugins in `store` instead of `.vibranium/plugins/` and `vibranium.lock`.
    #[must_use]
    pub fn plugins(mut self, store: Arc<dyn PluginStore>) -> Self {
        self.plugins = Some(store);
        self
    }

    /// Sends each plugin's stderr where `stderr` says: a UI drawing on the terminal logs it
    /// instead of letting it through.
    #[must_use]
    pub const fn plugin_stderr(mut self, stderr: PluginStderr) -> Self {
        self.plugin_processes.stderr = stderr;
        self
    }

    /// Confines each plugin on Linux by starting it through `launcher`, the `vc` program, which
    /// [`crate::launch_plugin`] turns into the plugin launcher. Without one, a plugin on Linux
    /// runs unconfined; on macOS it runs under Seatbelt either way (D254).
    #[must_use]
    pub fn plugin_launcher(mut self, launcher: PathBuf) -> Self {
        self.plugin_processes.launcher = Some(launcher);
        self
    }

    /// Reads the process's use of the machine through `probe` instead of the system's.
    #[must_use]
    pub fn host_probe(mut self, probe: Arc<dyn HostProbe>) -> Self {
        self.host = Some(probe);
        self
    }

    /// Opens `vc mock`'s port with `listener` instead of hyper's HTTP/1 server (D995).
    #[must_use]
    pub fn listener(mut self, listener: Arc<dyn HttpListen>) -> Self {
        self.listener = Some(listener);
        self
    }

    /// The engine.
    ///
    /// # Errors
    ///
    /// [`EngineError::Sources`] when the project folder cannot be opened.
    pub fn build(self) -> Result<Engine, EngineError> {
        let (sources, writer) = source_ports(&self.root, self.sources, self.writer)?;
        let compile_cache = self.compile_cache.unwrap_or_else(|| Arc::new(FsCompileCache::new(&self.root)));
        let clock = self.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let vcs = self.vcs.unwrap_or_else(|| Arc::new(GitVcs::new(&self.root)));
        let commands = self.commands.unwrap_or_else(|| Arc::new(ProcessRunner::new()));
        let (history, history_reader) = self.history.unzip();
        let keychain = self.keychain.or_else(os_keychain);
        let (cache, watcher, auth, browser) = (self.cache, self.watcher, self.auth, self.browser);
        let watcher = watcher.unwrap_or_else(|| Arc::new(NotifyWatcher::new(&self.root)));
        Ok(Engine {
            plugins: self.plugins.unwrap_or_else(|| Arc::new(FsPluginStore::new(&self.root))),
            confiner: Arc::new(Confiner::new(self.plugin_processes.launcher.clone())),
            plugin_processes: self.plugin_processes,
            root: self.root,
            sources,
            writer,
            compile_cache,
            clock,
            // Read before `environment` moves out of the builder.
            scratch_sources: scratchpad_sources(self.scratchpad, self.environment.as_deref()),
            environment: self.environment,
            transports: transports(self.transport_factory, self.transport),
            streams: self.streams,
            vcs,
            commands,
            hooks: self.hooks,
            user_config: self.user_config,
            history,
            history_reader,
            approvals: self.approvals,
            keychain,
            cache,
            watcher,
            auth,
            browser,
            device_sign_in: self.device_sign_in,
            notifiers: self.notifiers,
            host: self.host.unwrap_or_else(|| Arc::new(SystemHostProbe)),
            listener: self.listener.unwrap_or_else(|| Arc::new(HttpListener::new())),
            scratchpad: self.scratchpad,
        })
    }
}

impl fmt::Debug for EngineBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EngineBuilder").field("root", &self.root).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "protocols_tests.rs"]
mod protocols_tests;
