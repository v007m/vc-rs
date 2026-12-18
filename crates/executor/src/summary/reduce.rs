//! `reduce` (D1318): a summary job to its result, cell by cell, then its status (D1319, D1320).
//! It is pure: the run shell carries it out on a worker.

use std::collections::BTreeSet;

use vc_diagnostics::Code;
use vc_model::{
    CellSummary, Failure, GateVerdict, MATRIX_CELLS, Summary, SummaryEntry, SummaryResult, SummaryStatus, Test,
    partial_text,
};

use super::columns::ReduceCx;
use super::job::{SummaryJob, TestRuns};
use super::shape::{Pick, Shape, Written, count};
use crate::Judge;

/// `job` reduced: each cell of its test's summary, each gate judged with `judge`, and the status.
pub fn reduce(cx: ReduceCx<'_>, job: &SummaryJob, judge: &Judge<'_>) -> SummaryResult {
    let (planned, ran, scope) = (job.runs.planned, count(job.runs.ran.len()), job.runs.scope);
    let partial = scope.picks_some() || ran < planned;
    let status = SummaryStatus::Partial;
    let mut result = SummaryResult { test: job.test, status, cells: Vec::new(), failure: None, planned, ran, scope };
    let Some(test) = cx.program.tests.get(&job.test) else { return result };
    let Some(summary) = test.summary.as_deref() else { return result };
    let entries = written(summary, &job.runs);
    let shape = Shape { cx, test, summary, job, judged: !partial, entries };
    let mut failures = Vec::new();
    for cell in cells(test, &job.runs, partial) {
        let (cell, found) = shape.cell(cell, judge);
        result.cells.push(cell);
        failures.extend(found);
    }
    result.status = status_of(&result.cells, partial, job.allowed);
    result.failure = if partial { Some(not_judged(&result)) } else { failures.into_iter().next() };
    result
}

/// The entries to reduce, in written order, then `overall`. A summary with no `scores` measures
/// every label its instances scored (D1317).
fn written(summary: &Summary, runs: &TestRuns) -> Vec<Written> {
    let mut written: Vec<Written> = if summary.scores.is_empty() {
        let seen: BTreeSet<&String> = runs.ran.iter().flat_map(|sampled| sampled.samples.labels.keys()).collect();
        seen.into_iter().map(|label| Written::label(label, SummaryEntry::measured(summary.span))).collect()
    } else {
        summary.scores.iter().map(|(label, entry)| Written::label(label, entry.clone())).collect()
    };
    if let Some(entry) = &summary.overall {
        let labels = written.iter().map(|written| written.name().to_owned()).collect();
        written.push(Written { target: "overall".to_owned(), entry: entry.clone(), pick: Pick::Overall(labels) });
    }
    written
}

/// The cells to report: every cell of the matrix, or in a partial summary those that ran.
fn cells(test: &Test, runs: &TestRuns, partial: bool) -> Vec<Option<u32>> {
    let Some(matrix) = &test.matrix else { return vec![None] };
    if partial {
        let seen: BTreeSet<u32> = runs.ran.iter().filter_map(|sampled| sampled.slot.cell).collect();
        return seen.into_iter().map(Some).collect();
    }
    (0..matrix.cells().min(count(MATRIX_CELLS))).map(Some).collect()
}

/// Partial when not every planned instance ran; failed when a gate failed or could not be
/// computed, which `allowFailure` allows (D248); else passed.
fn status_of(cells: &[CellSummary], partial: bool, allowed: bool) -> SummaryStatus {
    let gates = cells.iter().flat_map(|cell| &cell.gates);
    let failed = gates.into_iter().any(|gate| matches!(gate.verdict, GateVerdict::Fail | GateVerdict::Error));
    match (partial, failed) {
        (true, _) => SummaryStatus::Partial,
        (false, true) if allowed => SummaryStatus::AllowedFailure,
        (false, true) => SummaryStatus::Failed,
        (false, false) => SummaryStatus::Passed,
    }
}

/// Why a partial summary's gates were not judged (V5152): how much ran, and why not all (D1347).
fn not_judged(result: &SummaryResult) -> Failure {
    let ran = partial_text((result.ran, result.planned, result.scope));
    let message = format!("the summary is partial: {ran}; its gates were not judged");
    Failure::new(message).with_code(Code::V5152.to_string())
}

#[cfg(test)]
#[path = "reduce_tests.rs"]
mod tests;
