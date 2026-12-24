//! The History tab's reads: the newest stored runs with the tests' trends, and two runs compared.

use vc_engine::{Engine, RunFilter, SLOWER};

use crate::screen::Update;

/// The stored runs the History tab lists, and the runs its trends cover (G15).
const RUNS: usize = 30;

/// The newest stored runs `filter` counts and the tests' trends over them.
pub fn history(engine: &Engine, filter: &RunFilter) -> Update {
    let read = engine.history(RUNS, filter).and_then(|report| Ok((report, engine.trends(RUNS, filter)?)));
    match read {
        Ok((report, trends)) => Update::History { runs: report.runs().to_vec(), trends },
        Err(error) => Update::HistoryFailed(error.to_string()),
    }
}

/// The stored run numbered `run`, as `vc history show` reads it.
pub fn stored(engine: &Engine, run: u64) -> Update {
    match engine.stored(&run.to_string()) {
        Ok(stored) => Update::Stored(Box::new(stored)),
        Err(error) => Update::StoredFailed(error.to_string()),
    }
}

/// The run numbered `after` against the one numbered `before`, as `vc history compare` has it.
pub fn compare(engine: &Engine, before: u64, after: u64) -> Update {
    match engine.compare_runs((&before.to_string(), &after.to_string()), SLOWER) {
        Ok(compared) => Update::Compared(Box::new(compared)),
        Err(error) => Update::CompareFailed { before, after, reason: error.to_string() },
    }
}
