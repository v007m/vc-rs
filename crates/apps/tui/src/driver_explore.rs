//! The Explore tab's reads and writes: the project's apis and tests, an explanation, and a skip
//! or unskip written, then the project read again.

use std::time::Duration;

use vc_engine::{Changes, Engine, EngineError, ExplainRequest, SelectRequest};

use crate::screen::Update;

/// The project's apis, then its tests, from one read of it; only those in the files changed in
/// the last `changed_since` when one is given.
pub fn explore(engine: &Engine, changed_since: Option<Duration>) -> Update {
    let select = SelectRequest { changed_since, ..SelectRequest::default() };
    match engine.catalog(&select) {
        Ok(report) => Update::Explored { items: report.items, notices: report.notices },
        Err(error) => Update::ExploreFailed(error.to_string()),
    }
}

/// How a run under `profiles` sees the test or api `id`.
pub fn explain(engine: &Engine, id: String, profiles: Vec<String>) -> Update {
    match engine.explain(&id, &ExplainRequest { profiles, ..ExplainRequest::default() }) {
        Ok(report) => Update::Explained { id, text: report.text },
        Err(error) => Update::ExplainFailed { id, reason: error.to_string() },
    }
}

/// The test a skip or unskip is of, whether it skips, and the Explore tab's window.
pub type Quarantined = (String, bool, Option<Duration>);

/// Writes the skip or unskip `changes` of `target`, then reads the project again, in the files
/// changed in the last `window` when one is given.
pub fn edited(
    engine: &Engine,
    changes: Result<Changes, EngineError>,
    (target, skipped, window): Quarantined,
) -> Vec<Update> {
    match changes.and_then(|changes| engine.write(&changes)) {
        Ok(()) => vec![Update::Quarantined { target, skipped }, explore(engine, window)],
        Err(error) => vec![Update::SkipFailed(error.to_string())],
    }
}
