//! The History tab's reads: the newest stored runs with the tests' trends, and two runs' tests.

use vc_engine::{Engine, RunFilter};

use crate::screen::Update;

/// The stored runs the History tab lists, and the runs its trends cover (G15).
const RUNS: usize = 30;

/// The newest stored runs and the tests' trends over them.
pub fn history(engine: &Engine) -> Update {
    let read = engine
        .history(RUNS, &RunFilter::default())
        .and_then(|report| Ok((report, engine.trends(RUNS, &RunFilter::default())?)));
    match read {
        Ok((report, trends)) => Update::History { runs: report.runs().to_vec(), trends },
        Err(error) => Update::HistoryFailed(error.to_string()),
    }
}

/// The tests of the runs numbered `before` and `after`.
pub fn compare(engine: &Engine, before: u64, after: u64) -> Update {
    let tests = |run: u64| engine.stored(&run.to_string()).map(|stored| (run, stored.tests().to_vec()));
    match tests(before).and_then(|before| Ok((before, tests(after)?))) {
        Ok((before, after)) => Update::Compared { before, after },
        Err(error) => Update::CompareFailed { before, after, reason: error.to_string() },
    }
}
