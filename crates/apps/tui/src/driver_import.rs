//! The Import tab's work: drafting an import, nothing written, then writing the draft; and how
//! an engine error is told, as the CLI prints it.

use std::path::Path;

use vc_engine::{Changes, Engine, EngineError, ImportRequest};

use crate::screen::Update;

/// Drafts an import: the spec found as `vc import` finds it, fetched and read, the files it
/// would make passed through the compile guard, nothing written. It runs on the blocking
/// thread a read is carried out on.
pub fn draft(engine: &Engine, base: &Path, request: ImportRequest) -> Update {
    let drafted = tokio::runtime::Handle::current().block_on(drafted(engine, base, request));
    drafted.map_or_else(|error| Update::ImportFailed(told(&error)), Update::Drafted)
}

/// The draft of `request`, its source a path in the project when it was typed as a path from
/// `base`.
async fn drafted(engine: &Engine, base: &Path, mut request: ImportRequest) -> Result<Changes, EngineError> {
    request.source = engine.spec_location(base, &request.source)?;
    engine.import(&request).await
}

/// Writes a drafted import.
pub fn written(engine: &Engine, changes: &Changes) -> Update {
    match engine.write(changes) {
        Ok(()) => Update::Written(changes.titles.clone()),
        Err(error) => Update::ImportFailed(told(&error)),
    }
}

/// `error`'s text, then its help on a line of its own, as the CLI prints them.
pub fn told(error: &EngineError) -> String {
    error.help().map_or_else(|| error.to_string(), |help| format!("{error}\nhelp: {help}"))
}
