//! The builder's defaults for the ports given together or not at all: the project's sources and
//! writer, the ports rooted in the project folder, the transport factory, the OS keychain and the
//! clocks.

use std::path::Path;
use std::sync::Arc;

use vc_adapter_http::HttpTransports;
use vc_adapter_secrets::OsKeychain;
use vc_adapter_system::{
    FsCompileCache, FsSources, GitVcs, NotifyWatcher, SteppingClock, SystemClock, SystemEnvironment, UserData,
};
use vc_interfaces::{
    Clock, CompileCacheStore, Environment, FileWatcher, Keychain, SourceProvider, SourceWriter, Transport,
    TransportFactory, Vcs,
};

use crate::capture::STEP_MS;
use crate::{Capture, EngineError};

/// The engine's clock, and the wall clock a load run is timed by.
type Clocks = (Arc<dyn Clock>, Arc<dyn Clock>);

/// The compile cache, version control and file watcher, each when given.
type GivenFolderPorts = (Option<Arc<dyn CompileCacheStore>>, Option<Arc<dyn Vcs>>, Option<Arc<dyn FileWatcher>>);

/// The compile cache, version control and file watcher.
type FolderPorts = (Arc<dyn CompileCacheStore>, Arc<dyn Vcs>, Arc<dyn FileWatcher>);

/// The project's sources, and the writer for them when there is one.
type SourcePorts = (Arc<dyn SourceProvider>, Option<Arc<dyn SourceWriter>>);

/// The project's sources and writer: those given, else the project folder's.
pub fn source_ports(
    root: &Path,
    sources: Option<Arc<dyn SourceProvider>>,
    writer: Option<Arc<dyn SourceWriter>>,
) -> Result<SourcePorts, EngineError> {
    let folder = FsSources::new(root);
    let sources: Arc<dyn SourceProvider> = match sources {
        Some(sources) => sources,
        None => Arc::new(folder.clone().map_err(|error| EngineError::Sources { reason: error.to_string() })?),
    };
    let writer = writer.or_else(|| folder.ok().map(|folder| Arc::new(folder) as Arc<dyn SourceWriter>));
    Ok((sources, writer))
}

/// The factory each run's transport comes from: `factory`, else one that checks `http.tls` and
/// gives `transport`, else the HTTP adapter's.
pub fn transports(
    factory: Option<Arc<dyn TransportFactory>>,
    transport: Option<Arc<dyn Transport>>,
) -> Arc<dyn TransportFactory> {
    factory.unwrap_or_else(|| {
        transport.map_or_else(
            || Arc::new(HttpTransports::new()) as Arc<dyn TransportFactory>,
            |transport| Arc::new(HttpTransports::fixed(transport)),
        )
    })
}

/// The ports rooted in the project folder, each as `given` or else its default in `root`: the
/// compile cache in `.vibranium/cache`, git, and the file watcher.
pub fn folder_ports(root: &Path, given: GivenFolderPorts) -> FolderPorts {
    let (cache, vcs, watcher) = given;
    (
        cache.unwrap_or_else(|| Arc::new(FsCompileCache::new(root))),
        vcs.unwrap_or_else(|| Arc::new(GitVcs::new(root))),
        watcher.unwrap_or_else(|| Arc::new(NotifyWatcher::new(root))),
    )
}

/// The operating system's keychain, when it has one.
pub fn os_keychain() -> Option<Arc<dyn Keychain>> {
    OsKeychain::platform().ok().map(|os| Arc::new(os) as Arc<dyn Keychain>)
}

/// The Scratch Pad's sources in the user data folder `environment` names, read by
/// `scratchpad:` imports (D1690); `None` in the Scratch Pad itself, or when it was never made.
pub fn scratchpad_sources(scratchpad: bool, environment: Option<&dyn Environment>) -> Option<Arc<dyn SourceProvider>> {
    if scratchpad {
        return None;
    }
    let data =
        environment.map_or_else(|| UserData::default_path(&SystemEnvironment::capture()), UserData::default_path)?;
    let folder = FsSources::new(&data.join(UserData::SCRATCHPAD)).ok()?;
    Some(Arc::new(folder))
}

/// The engine's clock, and the wall clock a load run is timed by: `given` for both; else under
/// `capture` a stepping clock and the system clock, so a load run's CPU use and length stay true
/// (#187); else the system clock for both.
pub fn clocks(given: Option<Arc<dyn Clock>>, capture: Option<Capture>) -> Clocks {
    let system: Arc<dyn Clock> = Arc::new(SystemClock);
    match (given, capture) {
        (Some(given), _) => (Arc::clone(&given), given),
        (None, Some(capture)) => (Arc::new(SteppingClock::new(capture.start_ms(), STEP_MS)), system),
        (None, None) => (Arc::clone(&system), system),
    }
}
