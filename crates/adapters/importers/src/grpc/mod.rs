//! The `grpc` importer (D790): one api file per service and one api per rpc, from the
//! descriptors the engine read for a `.proto` or asked a server's reflection for.

mod draft;
#[cfg(test)]
mod fixture;
mod skeleton;

use async_trait::async_trait;
use prost_reflect::{DescriptorPool, ServiceDescriptor};
use vc_interfaces::{ImportDraft, ImportError, ImportOptions, ImportSource, Importer};

/// The package of the reflection services a server lists beside its own.
const REFLECTION: &str = "grpc.reflection.";

/// Reads an encoded `FileDescriptorSet`. Its location is a server URL (`grpc://host:port`) when
/// the engine asked the server's reflection, else the `.proto`'s import name under a proto root.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct GrpcImporter;

#[async_trait]
impl Importer for GrpcImporter {
    async fn read(&self, source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
        let invalid = |reason: String| ImportError::Invalid { location: source.location.clone(), reason };
        if !opts.include.is_empty() || !opts.only.is_empty() {
            return Err(invalid("a gRPC import takes no `--include` or `--operation`: it drafts every rpc".to_owned()));
        }
        let pool = DescriptorPool::decode(source.bytes.as_slice())
            .map_err(|error| invalid(format!("its descriptors do not load: {error}")))?;
        let missing = || invalid("its descriptors hold no such file".to_owned());
        let services = services(&pool, &source.location).ok_or_else(missing)?;
        if services.is_empty() {
            return Err(invalid("it defines no service".to_owned()));
        }
        draft::draft(&services, &source.location, opts).map_err(invalid)
    }

    fn read_help(&self) -> Option<&'static str> {
        Some("give a `.proto` under a `grpc.protoRoots` folder, or a `grpc://` or `grpcs://` server with reflection")
    }

    fn reads_descriptors(&self) -> bool {
        true
    }
}

/// The services to draft: every one the server lists but reflection's own, or those the
/// `.proto` at `location` defines; `None` when the descriptors have no such file.
fn services(pool: &DescriptorPool, location: &str) -> Option<Vec<ServiceDescriptor>> {
    if location.contains("://") {
        return Some(pool.services().filter(|service| !service.full_name().starts_with(REFLECTION)).collect());
    }
    Some(pool.get_file_by_name(location)?.services().collect())
}

#[cfg(test)]
mod tests;
