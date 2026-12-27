//! `scratchpad:<fileId>` and `scratchpad:` import sources (D1690): the Scratch Pad's collections,
//! read by file ID only from the folder the builder found, never by a path the caller gives, and
//! drafted by the `vibranium` importer for the recorded import to place.

use std::sync::Arc;

use vc_adapter_importers::ImporterRegistry;
use vc_interfaces::{ImportDraft, ImportOptions, ImportSource, SourceFilter, SourceProvider};
use vc_model::{FileKind, SourceFile};

use crate::authoring::refused;
use crate::fetch::ProjectFetcher;
use crate::import::unmatched;
use crate::spec_headers::SpecHeaders;
use crate::{Engine, EngineError, ImportRequest};

/// The prefix of a Scratch Pad source.
pub const SCRATCHPAD: &str = "scratchpad:";
const HELP: &str = "give `scratchpad:<fileId>` with a Scratch Pad collection's file ID, or `scratchpad:` for all";
/// The help on a collection the importer refuses to read.
const READ_HELP: &str = "change the Scratch Pad collection as the reason says, then save again";

impl Engine {
    /// The draft of the Scratch Pad collection `ids` names, or of every one when it is empty,
    /// keeping the apis `request.only` names; refused, naming them, when one of those names
    /// none (D1792).
    pub(crate) async fn scratchpad_draft(
        &self,
        ids: &str,
        request: &ImportRequest,
    ) -> Result<ImportDraft, EngineError> {
        if !ids.is_empty() && !file_id(ids) {
            return Err(refused(format!("`{SCRATCHPAD}{ids}` is not a file ID"), HELP));
        }
        let sources = self.scratch_sources.clone().ok_or_else(|| {
            let reason = if self.scratchpad { "this is the Scratch Pad" } else { "there is no Scratch Pad yet" };
            refused(reason.to_owned(), "open a project, then import from the Scratch Pad into it")
        })?;
        let files = collections(sources.as_ref(), ids)?;
        let fetcher = Arc::new(ProjectFetcher { sources, transport: None, headers: SpecHeaders::default() });
        let importer = ImporterRegistry::builtin()
            .create("vibranium", fetcher)
            .map_err(|error| refused(error.to_string(), HELP))?;
        let mut draft = ImportDraft::default();
        for file in files {
            let file_id = file.path.file_id().unwrap_or_default();
            let opts = ImportOptions { file_id, only: request.only.clone(), ..ImportOptions::default() };
            let source = ImportSource { location: file.path.as_str().to_owned(), bytes: file.text.into_bytes() };
            let read = importer.read(&source, &opts).await.map_err(|error| refused(error.to_string(), READ_HELP))?;
            merged(&mut draft, read);
        }
        let missed = unmatched(&draft, &request.only);
        if draft.groups.is_empty() || !missed.is_empty() {
            let named = if missed.is_empty() { request.only.join(" ") } else { missed.join(" ") };
            return Err(refused(format!("no Scratch Pad request matches `{named}`"), HELP));
        }
        Ok(draft)
    }
}

/// The Scratch Pad's api files `ids` (a file ID) names: that one, or all when it is empty.
fn collections(sources: &dyn SourceProvider, ids: &str) -> Result<Vec<SourceFile>, EngineError> {
    let found = sources.discover(&SourceFilter::default()).map_err(|error| refused(error.to_string(), HELP))?;
    let apis: Vec<SourceFile> = found.files.into_iter().filter(|file| file.kind() == Some(FileKind::Api)).collect();
    if ids.is_empty() {
        return Ok(apis);
    }
    let known: Vec<String> = apis.iter().filter_map(|file| file.path.file_id()).collect();
    let named: Vec<SourceFile> = apis.into_iter().filter(|file| file.path.file_id().as_deref() == Some(ids)).collect();
    if named.is_empty() {
        let help = format!("the Scratch Pad's collections are: {}", known.join(", "));
        return Err(refused(format!("the Scratch Pad has no collection `{ids}`"), &help));
    }
    Ok(named)
}

/// Whether `id` is a file ID: dotted words of lower-case letters, digits and `-`.
fn file_id(id: &str) -> bool {
    let word =
        |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    id.split('.').all(word)
}

/// `read` added to `draft` when it keeps an api: a collection it copies nothing from adds no
/// secret and no note, not even its base URL's (D1793).
fn merged(draft: &mut ImportDraft, read: ImportDraft) {
    if read.groups.iter().all(|group| group.apis.is_empty()) {
        return;
    }
    draft.groups.extend(read.groups.into_iter().filter(|group| !group.apis.is_empty()));
    draft.notes.extend(read.notes);
    for secret in read.secrets {
        if !draft.secrets.iter().any(|known| known.name == secret.name) {
            draft.secrets.push(secret);
        }
    }
}

#[cfg(test)]
#[path = "import_scratchpad_tests.rs"]
mod tests;
