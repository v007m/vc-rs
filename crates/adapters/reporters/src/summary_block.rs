//! The console's summary block (D1325, D1339): a summarised test's grid, at most four cells side
//! by side (later cells in another block), a cell's label cut to 28 characters and a value to 40,
//! then why it failed.
//! The spec reporter prints the blocks once the run ends, above the totals, as a summary comes
//! after its test's last instance and in no fixed order among other tests (D1339).

use std::fmt::Write as _;

use vc_model::{GridRow, Names, SummaryResult, SummaryStatus, summary_grid};

/// Cells shown side by side in one block.
const CELLS_PER_BLOCK: usize = 4;

/// The most characters a cell's label shows; a longer one ends in `…`.
const LABEL_WIDTH: usize = 28;

/// The most characters a value shows: room for a failed gate's `0.88 [0.79, 0.97] ✕ ≥0.9 at
/// lower 0.79`.
const VALUE_WIDTH: usize = 40;

/// `summary`'s block, headed by `mark` (the status glyph, painted as the caller paints).
pub fn block(names: &Names, summary: &SummaryResult, mark: &str) -> String {
    let grid = summary_grid(&summary.cells, summary.status, (summary.ran, summary.planned, summary.scope));
    let mut out = format!("{mark} summary  {}  {}\n", names.test(summary.test), grid.head);
    let (label, measure) = widths(&grid.rows);
    let shown = grid.columns.len().max(1);
    for start in (0..shown).step_by(CELLS_PER_BLOCK) {
        let columns = start..shown.min(start + CELLS_PER_BLOCK);
        let headers: Vec<String> =
            grid.columns.get(columns.clone()).unwrap_or_default().iter().map(|c| cut(c, LABEL_WIDTH)).collect();
        let picked = |row: &GridRow| -> Vec<String> {
            row.values.get(columns.clone()).unwrap_or_default().iter().map(|v| cut(v, VALUE_WIDTH)).collect()
        };
        let values: Vec<Vec<String>> = grid.rows.iter().map(picked).collect();
        let column_widths = column_widths(&headers, &values);
        if headers.iter().any(|header| !header.is_empty()) {
            let _ = writeln!(out, "{}", line(&" ".repeat(label + measure + 2), &headers, &column_widths));
        }
        for (row, cells) in grid.rows.iter().zip(&values) {
            let lead = format!("{:<label$}  {:<measure$}", row.label, row.measure);
            let _ = writeln!(out, "{}", line(&lead, cells, &column_widths));
        }
    }
    out.push_str(&ending(summary));
    out
}

/// `  <lead>  <value>  <value>`, padded to `widths`, without trailing spaces.
fn line(lead: &str, cells: &[String], widths: &[usize]) -> String {
    let mut out = format!("  {lead}");
    for (cell, width) in cells.iter().zip(widths) {
        let _ = write!(out, "  {cell:<width$}");
    }
    out.trim_end().to_owned()
}

/// The widths of the label and measure columns.
fn widths(rows: &[GridRow]) -> (usize, usize) {
    let widest = |pick: fn(&GridRow) -> &str| rows.iter().map(|row| pick(row).chars().count()).max().unwrap_or(0);
    (widest(|row| &row.label), widest(|row| &row.measure))
}

/// Each value column's width: its widest header or value.
fn column_widths(headers: &[String], values: &[Vec<String>]) -> Vec<usize> {
    let mut widths: Vec<usize> = headers.iter().map(|header| header.chars().count()).collect();
    for row in values {
        for (width, value) in widths.iter_mut().zip(row) {
            *width = (*width).max(value.chars().count());
        }
    }
    widths
}

/// `value`, cut to `width` characters with `…`.
fn cut(value: &str, width: usize) -> String {
    if value.chars().count() <= width {
        return value.to_owned();
    }
    let kept: String = value.chars().take(width.saturating_sub(1)).collect();
    format!("{kept}…")
}

/// Why the summary failed, was allowed to fail or was not judged; nothing when it passed.
fn ending(summary: &SummaryResult) -> String {
    let message = summary.failure.as_ref().map(|failure| failure.message.as_str());
    let said = match (summary.status, message) {
        (SummaryStatus::Failed, Some(message)) => format!("✕ summary failed: {message}"),
        (SummaryStatus::AllowedFailure, Some(message)) => format!("⚠ summary allowed to fail: {message}"),
        (SummaryStatus::Partial, Some(message)) => format!("- summary not judged: {message}"),
        _ => return String::new(),
    };
    format!("  {said}\n")
}

#[cfg(test)]
#[path = "summary_block_tests.rs"]
mod tests;
