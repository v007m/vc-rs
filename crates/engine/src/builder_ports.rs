//! The builder's defaults for the ports given together or not at all: the project's sources and
//! writer, the transport factory and the OS keychain.

use std::path::Path;
use std::sync::Arc;

use vc_adapter_http::HttpTransports;
use vc_adapter_secrets::OsKeychain;
use vc_adapter_system::FsSources;
use vc_interfaces::{Keychain, SourceProvider, SourceWriter, Transport, TransportFactory};

use crate::EngineError;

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

/// The operating system's keychain, when it has one.
pub fn os_keychain() -> Option<Arc<dyn Keychain>> {
    OsKeychain::platform().ok().map(|os| Arc::new(os) as Arc<dyn Keychain>)
}

