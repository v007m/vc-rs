//! The `graphql` importer (D348, D1866): one `type: graphql` api file from a schema, SDL or an
//! introspection result, with an api per `Query` and `Mutation` root field and the schema
//! copied beside it.

mod document;
mod draft;
mod sample;
mod schema;

use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{FetchError, ImportDraft, ImportError, ImportOptions, ImportSource, Importer, SpecFetcher};

use schema::Schema;

/// The byte order mark some editors and shells (PowerShell's `Out-File`) start a UTF-8 file
/// with; it is read past, and left out of the schema's copy.
const BOM: char = '\u{feff}';

/// Reads a GraphQL schema: an introspection result as JSON, else SDL, which the engine reads
/// through [`SpecFetcher::introspect`].
pub struct GraphqlImporter {
    fetcher: Arc<dyn SpecFetcher>,
}

impl GraphqlImporter {
    /// An importer that reads SDL through `fetcher`.
    #[must_use]
    pub fn new(fetcher: Arc<dyn SpecFetcher>) -> Self {
        Self { fetcher }
    }
}

#[async_trait]
impl Importer for GraphqlImporter {
    async fn read(&self, source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
        let invalid =
            |reason: &str| ImportError::Invalid { location: source.location.clone(), reason: reason.to_owned() };
        if !opts.include.is_empty() || !opts.only.is_empty() {
            return Err(invalid("a GraphQL import takes no `--include` or `--operation`: it drafts every root field"));
        }
        let text = std::str::from_utf8(&source.bytes).map_err(|_| invalid("it is not UTF-8 text"))?;
        let text = text.strip_prefix(BOM).unwrap_or(text);
        let json = text.trim_start().starts_with('{');
        let value = if json {
            self.fetcher.decode(&source.location, text.as_bytes())?
        } else {
            self.fetcher.introspect(&source.location, text.as_bytes()).map_err(|error| match error {
                FetchError::Undecodable { reason, .. } => invalid(&format!("it is not a GraphQL schema: {reason}")),
                other => ImportError::Fetch(other),
            })?
        };
        let schema = Schema::read(&value)
            .ok_or_else(|| invalid("it is not an introspection result: no `__schema` with `types`"))?;
        let file = if json { "schema.json" } else { "schema.graphql" };
        draft::draft(&schema, (source, text, file), opts).map_err(|reason| invalid(&reason))
    }

    fn read_help(&self) -> Option<&'static str> {
        Some("give a GraphQL schema: SDL (`.graphql`), or an introspection result as JSON")
    }
}

#[cfg(test)]
mod tests;
