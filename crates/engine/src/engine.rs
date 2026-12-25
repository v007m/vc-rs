//! The engine apps talk to, and its ports as the builder filled them.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vc_adapter_plugins::Confiner;
use vc_interfaces::{
    AuthProvider, Browser, CacheStore, Clock, CommandRunner, CompileCacheStore, Environment, FileWatcher,
    HistoryReader, HistoryWriter, HookRunner, HostProbe, HttpListen, Keychain, NotifierFactory, PluginStore,
    SourceProvider, SourceWriter, StreamTransport, TransportFactory, Vcs,
};

use crate::builder::{ApprovalPorts, PluginProcesses};
/// The engine apps talk to: one per project.
pub struct Engine {
    pub(crate) root: PathBuf,
    pub(crate) sources: Arc<dyn SourceProvider>,
    /// `None` only when the sources were given and the root is not a folder to write into.
    pub(crate) writer: Option<Arc<dyn SourceWriter>>,
    pub(crate) compile_cache: Arc<dyn CompileCacheStore>,
    pub(crate) clock: Arc<dyn Clock>,
    /// What a load run's length and CPU use are timed by: the clock, except under capture, where
    /// it is the system clock, so those figures stay true (#187).
    pub(crate) wall: Arc<dyn Clock>,
    pub(crate) environment: Option<Arc<dyn Environment>>,
    pub(crate) transports: Arc<dyn TransportFactory>,
    pub(crate) streams: Option<Arc<dyn StreamTransport>>,
    pub(crate) vcs: Arc<dyn Vcs>,
    pub(crate) commands: Arc<dyn CommandRunner>,
    pub(crate) hooks: Option<Arc<dyn HookRunner>>,
    pub(crate) user_config: Option<PathBuf>,
    pub(crate) history: Option<Arc<dyn HistoryWriter>>,
    pub(crate) history_reader: Option<Arc<dyn HistoryReader>>,
    pub(crate) approvals: Option<ApprovalPorts>,
    pub(crate) keychain: Option<Arc<dyn Keychain>>,
    pub(crate) cache: Option<Arc<dyn CacheStore>>,
    pub(crate) watcher: Arc<dyn FileWatcher>,
    pub(crate) auth: Option<Arc<dyn AuthProvider>>,
    pub(crate) browser: Option<Arc<dyn Browser>>,
    /// Whether the system browser shows a device sign-in's code (D1541).
    pub(crate) device_sign_in: bool,
    pub(crate) notifiers: Option<Arc<dyn NotifierFactory>>,
    pub(crate) plugins: Arc<dyn PluginStore>,
    pub(crate) plugin_processes: PluginProcesses,
    /// How every plugin host confines its plugin, asking the OS once whether it can.
    pub(crate) confiner: Arc<Confiner>,
    /// What the process uses of the machine, for a load run's Hosts panel (D676).
    pub(crate) host: Arc<dyn HostProbe>,
    /// Opens `vc mock`'s port (D995).
    pub(crate) listener: Arc<dyn HttpListen>,
    pub(crate) scratchpad: bool,
    /// The Scratch Pad's sources, which `scratchpad:` imports read (D1690); `None` in it.
    pub(crate) scratch_sources: Option<Arc<dyn SourceProvider>>,
    /// Capture mode, when on (#187).
    pub(crate) capture: Option<crate::Capture>,
}

impl Engine {
    /// The project root, as the builder was given it.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `path`, from `base` when it is relative, as a path in the project with `/` between its
    /// parts, links resolved; `None` when it is not a file or folder in the project.
    /// Whether the root is the Scratch Pad (D1681), not a project.
    #[must_use]
    pub const fn is_scratchpad(&self) -> bool {
        self.scratchpad
    }

    #[must_use]
    pub fn project_path(&self, base: &Path, path: &Path) -> Option<String> {
        vc_adapter_system::project_path(&self.root, &base.join(path))
    }

    /// Now, by the engine's clock, in milliseconds since the Unix epoch.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    /// The gauges a load run's ticks read their host figures from, starting now.
    pub(crate) fn gauges(&self) -> crate::load_gauges::Gauges {
        crate::load_gauges::Gauges::new(Arc::clone(&self.host), Arc::clone(&self.transports), Arc::clone(&self.wall))
    }
}

impl fmt::Debug for Engine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine").field("root", &self.root).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "streams_tests.rs"]
mod streams_tests;

#[cfg(test)]
#[path = "scratchpad_tests.rs"]
mod scratchpad_tests;
