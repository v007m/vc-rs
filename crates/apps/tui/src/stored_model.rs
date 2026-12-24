//! A stored run as the Run tab's views show a live one (D1587): `o` on the History tab reads
//! it (`Engine::stored`), and the Run tab lists its tests by file with their checks and
//! reasons until the next run starts. The history keeps no source spans, transcripts or
//! exchanges with a test's row (the snapshot keeps some, apart), so the test view lists no
//! steps and its excerpts are left out.

use std::time::Duration;

use vc_engine::{CheckKind, CheckRow, StoredRun, TestRow, TestStatus, instance_label};

use super::{Finished, Phase, RunModel};
use crate::check_line::CheckLine;
use crate::run_tree;
use crate::theme::clean;

impl RunModel {
    /// The Run tab's model of `run`, read from the history.
    pub fn stored(run: &StoredRun) -> Self {
        let row = run.run();
        let mut model = Self { phase: Phase::Stored(row.id.get()), totals: row.totals, ..Self::default() };
        for (key, test) in run.tests().iter().filter(|test| !test.summary).enumerate() {
            let finished = finished(key, test);
            let file = test.test_id.split_once('#').map_or("", |(file, _)| file).to_owned();
            run_tree::finished(&mut model.files, (file, finished), None);
            (model.planned, model.ended) = (model.planned + 1, key + 1);
        }
        model
    }
}

/// `test`, stored, as the `key`th test finished; the stored order is the order it keeps.
pub fn finished(key: usize, test: &TestRow) -> Finished {
    let status = test.status.unwrap_or(TestStatus::Skipped);
    let blocked = test.blocked_by.as_ref().map(|by| format!("blocked by {by}"));
    let reason = test.message.clone().or_else(|| test.reason.clone()).or(blocked).map(|reason| clean(&reason));
    Finished {
        test: test.test_id.clone(),
        label: clean(&run_tree::inner(&instance_label(test))),
        status,
        key,
        order: (0, key),
        attempts: test.attempts.max(1),
        duration: Duration::try_from_secs_f64(test.duration_ms / 1_000.0).unwrap_or_default(),
        location: None,
        tags: Vec::new(),
        reason,
        steps: Vec::new(),
        checks: test.checks.iter().map(check).collect(),
        conversations: Vec::new(),
    }
}

/// A stored check: its label and line, and for a failed one what it expected and got.
pub fn check(row: &CheckRow) -> CheckLine {
    let got = row.actual.as_deref().unwrap_or("nothing");
    let score = row.score.as_ref().map(|score| {
        let value = score.value.map_or_else(|| score.verdict.clone(), |value| format!("{value:.2}"));
        if score.gates { value } else { format!("{value} measured") }
    });
    CheckLine {
        passed: row.passed,
        label: clean(&row.kind),
        line: (row.line > 0).then_some(row.line),
        at: None,
        diff: None,
        detail: (!row.passed).then(|| clean(&format!("expected {}, got {got}", expected(row)))),
        score,
        unknown: false,
        critique: None,
    }
}

/// A stored check's expected value as a live one prints: one status bare, `201` (D1631).
fn expected(row: &CheckRow) -> String {
    let value = serde_json::from_str(&row.expected).ok();
    let shown =
        CheckKind::from_key(&row.kind).zip(value.as_ref()).and_then(|(kind, value)| kind.expected_readout(value));
    shown.unwrap_or_else(|| row.expected.clone())
}

#[cfg(test)]
#[path = "stored_model_tests.rs"]
mod tests;
