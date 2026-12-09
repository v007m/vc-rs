//! The guide's look at the project (`vc guide`, D986): `vc check`, the runs since the step
//! began and the files the step is about, as the step checks read them. It blocks, so the
//! terminal loop calls it on a blocking task.

use std::collections::BTreeMap;

use vc_engine::{CheckReport, CheckRequest, Engine, EngineError, RunFilter, RunRow, TestStatus};

use crate::guide_check::{Found, RunSeen, Seen};

/// How many of the newest runs a look reads: the learner runs one at a time.
const RUNS: usize = 5;

/// What the guide sees of `engine`'s project: the check, the finished runs that started at or
/// after `since_ms`, newest first, and the text of each of `paths` that is there.
///
/// # Errors
///
/// The engine's error when the project or the history cannot be read.
pub fn look(engine: &Engine, since_ms: u64, paths: &[String]) -> Result<Seen, EngineError> {
    let report = engine.check(&CheckRequest::default())?;
    let diagnostics = found(&report);
    let history = engine.history(RUNS, &RunFilter::default())?;
    let latest = history.runs().first().map(|run| run.id.to_string());
    let since = history.runs().iter().filter(|run| run.start.started_ms >= since_ms && run.finished_ms.is_some());
    let runs = since.map(|run| seen_run(engine, run)).collect::<Result<Vec<_>, _>>()?;
    let files: BTreeMap<String, String> = paths
        .iter()
        .filter_map(|path| std::fs::read_to_string(engine.root().join(path)).ok().map(|text| (path.clone(), text)))
        .collect();
    Ok(Seen { checked: true, diagnostics, runs, files, latest })
}

/// The newest run's number, to tell when another lands without reading the whole project.
///
/// # Errors
///
/// The engine's error when the history cannot be read.
pub fn latest(engine: &Engine) -> Result<Option<String>, EngineError> {
    Ok(engine.history(1, &RunFilter::default())?.runs().first().map(|run| run.id.to_string()))
}

/// The diagnostics of `report`, each with its file's path.
fn found(report: &CheckReport) -> Vec<Found> {
    let found = report.diagnostics.iter().map(|diagnostic| {
        let span = &diagnostic.primary.span;
        let path = report.files.get(span.file).map(|file| file.path.as_str().to_owned()).unwrap_or_default();
        let message = diagnostic.message.lines().next().unwrap_or_default().to_owned();
        Found { code: diagnostic.code.to_string(), message, path, line: span.start.line, error: diagnostic.is_error() }
    });
    found.collect()
}

/// `run`'s tests, each with whether it passed.
fn seen_run(engine: &Engine, run: &RunRow) -> Result<RunSeen, EngineError> {
    let stored = engine.stored(&run.id.to_string())?;
    let passed = |status: &Option<TestStatus>| matches!(status, Some(TestStatus::Passed | TestStatus::Flaky));
    let tests = stored.tests().iter().map(|test| (test.test_id.clone(), passed(&test.status))).collect();
    Ok(RunSeen { id: run.id.to_string(), tests })
}

#[cfg(test)]
#[path = "guide_look_tests.rs"]
mod tests;
