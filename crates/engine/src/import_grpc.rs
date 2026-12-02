//! `vc import grpc`: an api file per service of a `.proto` in the project, or of a server that
//! answers gRPC reflection (D842).

use std::collections::BTreeMap;

use vc_interfaces::{ImportOptions, ImportSource, Importer};
use vc_model::{Failure, SourcePath};

use crate::authoring::{Authoring, refused};
use crate::create_api::config;
use crate::project::sources_error;
use crate::{Changes, Engine, EngineError, ImportRequest, import_write};

const PROTO_HELP: &str = "give a `.proto` under a `grpc.protoRoots` folder, or the server's `grpc://host:port`";
const REFLECTION_HELP: &str = "start the server with reflection on, or import its `.proto` from the project";
const READ_HELP: &str = "fix the `.proto`, or import another one";

impl Engine {
    /// As [`Engine::import`], for an importer that reads descriptors: built from the `.proto` the
    /// source names in the project, or asked of the server its URL names. Nothing is fetched
    /// for a pasted text or a `--header`, which are refused.
    pub(crate) async fn import_descriptors(
        &self,
        project: &Authoring,
        importer: &dyn Importer,
        request: &ImportRequest,
    ) -> Result<Changes, EngineError> {
        unsent(request)?;
        let source = if request.source.contains("://") {
            self.reflected(&request.source).await?
        } else {
            self.proto(project, &request.source)?
        };
        let opts = ImportOptions {
            file_id: request.file_id.clone().unwrap_or_default(),
            tests: request.tests,
            negative: request.negative,
            auth: request.auth,
            include: request.include.clone(),
            only: request.only.clone(),
            ..ImportOptions::default()
        };
        let draft = importer.read(&source, &opts).await.map_err(|error| refused(error.to_string(), READ_HELP))?;
        let (changes, _) = import_write::drafted(project, &draft, request)?;
        self.guarded(project, changes)
    }

    /// The descriptors of every service the server at `url` lists through reflection.
    async fn reflected(&self, url: &str) -> Result<ImportSource, EngineError> {
        let transport = self.import_transport().await?;
        let bytes = vc_executor::reflected_descriptors(transport, url).await.map_err(unreflected)?;
        Ok(ImportSource { location: url.to_owned(), bytes })
    }

    /// The descriptors of the `.proto` at project path `path` and what it imports, read from
    /// every `.proto` under the config's `grpc.protoRoots`; located at its import name.
    fn proto(&self, project: &Authoring, path: &str) -> Result<ImportSource, EngineError> {
        let roots = vc_compiler::proto_roots(Some(Authoring::open(config(project)?)?.document.root()));
        let under = |asset: &SourcePath| {
            vc_compiler::is_proto(asset.as_str()) && vc_compiler::import_name(&roots, asset.as_str()).is_some()
        };
        let protos: Vec<SourcePath> = self.discover()?.assets.into_iter().filter(under).collect();
        let read = self.sources.read(&protos).map_err(sources_error)?;
        if let Some(problem) = read.problems.first() {
            return Err(refused(problem.to_string(), READ_HELP));
        }
        let texts: BTreeMap<String, String> =
            read.files.into_iter().map(|file| (file.path.as_str().to_owned(), file.text.as_str().to_owned())).collect();
        let (location, bytes) = vc_compiler::proto_descriptors(texts, roots, path)
            .map_err(|why| refused(format!("{path}: {why}"), PROTO_HELP))?;
        Ok(ImportSource { location, bytes })
    }
}

/// Refuses what a gRPC import would not use: a pasted text, which has no imports to read, and
/// `--header`, which reflection does not send.
fn unsent(request: &ImportRequest) -> Result<(), EngineError> {
    if request.text.is_some() {
        return Err(refused("a gRPC import reads a `.proto` in the project, not a pasted text".to_owned(), PROTO_HELP));
    }
    if !request.headers.is_empty() {
        let help = "import without `--header`; the api file's `headers` are sent as metadata on each call";
        return Err(refused("a gRPC import sends no `--header`".to_owned(), help));
    }
    Ok(())
}

/// The refusal for a reflection that failed, its code first.
fn unreflected(failure: Failure) -> EngineError {
    let reason = match failure.code {
        Some(code) => format!("{code}: {}", failure.message),
        None => failure.message,
    };
    refused(reason, REFLECTION_HELP)
}

#[cfg(test)]
#[path = "import_grpc_tests.rs"]
mod tests;
