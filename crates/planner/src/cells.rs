//! A test's matrix cells (D1314–D1316): which of them run, under `--var`, and what they are
//! called; and what each planned summary needs (D1318, D1320).

use vc_model::{Matrix, PlannedSummary, SummaryScope, Test};

use crate::select::Pick;
use crate::{PlanError, PlanOptions};

/// The cells of a test that run.
#[derive(Debug, Default)]
pub struct Cells {
    /// Their indexes, in matrix order; `[None]` for a test without a matrix.
    pub run: Vec<Option<u32>>,
    /// Whether `--var` left some out (D1316).
    pub narrowed: bool,
}

impl Cells {
    /// The cells of `test` that run: every one, or those whose values the `--var` values name,
    /// compared as text (D1316).
    ///
    /// # Errors
    ///
    /// [`PlanError::NoSuchCell`] when no cell has the values asked for.
    pub fn of(test: &Test, options: &PlanOptions, name: impl Fn() -> String) -> Result<Self, PlanError> {
        let Some(matrix) = &test.matrix else { return Ok(Self { run: vec![None], narrowed: false }) };
        let mut run: Vec<u32> = (0..matrix.cells()).collect();
        let mut asked = Vec::new();
        for (var, wanted) in &options.cells {
            let Some(matching) = matrix.narrowed(var, wanted) else { continue };
            run.retain(|cell| matching.contains(cell));
            asked.push(format!("{var}={wanted}"));
        }
        if run.is_empty() {
            return Err(PlanError::NoSuchCell { test: name(), asked: asked.join(" · "), cells: labels(matrix) });
        }
        Ok(Self { narrowed: !asked.is_empty(), run: run.into_iter().map(Some).collect() })
    }

    /// Every cell of `test`: `[None]` without a matrix.
    pub fn every(test: &Test) -> Vec<Option<u32>> {
        test.matrix.as_ref().map_or_else(|| vec![None], |matrix| (0..matrix.cells()).map(Some).collect())
    }

    /// Each cell that runs, with its name for labels and `vc plan` (D1315).
    pub fn names<'m>(&'m self, matrix: Option<&'m Matrix>) -> impl Iterator<Item = (u32, String)> + 'm {
        let cells = self.run.iter().filter_map(|cell| *cell);
        cells.filter_map(move |cell| Some((cell, matrix?.label(cell)?)))
    }

    /// What the summary of `test`, picked by `pick`, needs: its baseline test, and whether it is
    /// partial, picked by `:n` or narrowed by `--var` (D1320), out of the `total` instances the
    /// test has (D1347).
    pub fn summary(&self, (test, total): (&Test, u32), pick: &Pick) -> Option<PlannedSummary> {
        let summary = test.summary.as_deref()?;
        let scope = SummaryScope { picked: matches!(pick, Pick::Ordinals(_)), narrowed: self.narrowed, total };
        Some(PlannedSummary { baseline: summary.baseline_test(), scope })
    }
}

/// Every cell's name, one per line in the error's help.
fn labels(matrix: &Matrix) -> Vec<String> {
    (0..matrix.cells()).filter_map(|cell| matrix.label(cell)).collect()
}
