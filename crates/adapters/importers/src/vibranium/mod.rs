//! The `vibranium` importer: a vc api file, from the Scratch Pad (`scratchpad:<fileId>`) or
//! another project, copied into this one (D1690, D1709). The engine's fetcher parses the YAML
//! with `vc-parser`, so this crate reads a parsed document; the config beside the file names
//! what a `${var.…}` base URL and every other var the apis read hold, under its default profile.

mod carried;
mod draft;
mod vars;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use vc_interfaces::{ImportDraft, ImportError, ImportOptions, ImportSource, Importer, SpecFetcher};

/// Reads a vc api file into a draft that keeps each api's keys as written.
pub struct VibraniumImporter {
    fetcher: Arc<dyn SpecFetcher>,
}

impl VibraniumImporter {
    /// An importer reading the config beside the api file through `fetcher`.
    #[must_use]
    pub fn new(fetcher: Arc<dyn SpecFetcher>) -> Self {
        Self { fetcher }
    }

    /// The `vars` of the config at the root above `location`, its default profile's over them;
    /// empty when there is none.
    async fn config_vars(&self, location: &str) -> Value {
        let Some(root) = root_of(location) else { return Value::Null };
        let config = format!("{root}{}", vc_model::CONFIG_FILES[0]);
        let Ok(bytes) = self.fetcher.fetch(&config).await else { return Value::Null };
        let doc = self.fetcher.decode(&config, &bytes).unwrap_or_default();
        vars::profiled(&doc)
    }
}

/// The project root above `location`: what comes before its first `services/` folder, so a
/// service named `web-services` keeps its root; `None` outside one.
fn root_of(location: &str) -> Option<&str> {
    if location.starts_with("services/") {
        return Some("");
    }
    location.find("/services/").and_then(|at| location.get(..=at))
}

#[async_trait]
impl Importer for VibraniumImporter {
    async fn read(&self, source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
        let invalid = |reason: String| ImportError::Invalid { location: source.location.clone(), reason };
        let doc = self.fetcher.decode(&source.location, &source.bytes).map_err(|error| invalid(error.to_string()))?;
        let vars = self.config_vars(&source.location).await;
        draft::draft(&doc, &vars, opts).map_err(invalid)
    }

    fn read_help(&self) -> Option<&'static str> {
        Some("give a vc api file (`services/<service>/<service>.api.yaml`) that `vc check` accepts")
    }

    fn local_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
