//! A test's summary in the Run tab's detail pane (D1325, D1341): the grid the console prints,
//! one cell after another, since the pane is too narrow for cells side by side. Each value keeps
//! its gate's mark, coloured by it.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use vc_engine::{GridRow, SummaryStatus};

use crate::run_model::SummaryLine;
use crate::theme::{self, clean};

/// The summary's lines: `✕ summary  2 cells · 240 instances`, each cell's label, its rows, then
/// why it failed.
pub fn summary_lines(summary: &SummaryLine) -> Vec<Line<'static>> {
    let (mark, style) = summary_mark(summary.status);
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("{mark} summary  "), style),
        Span::styled(clean(&summary.grid.head), theme::DIM),
    ])];
    let width = summary.grid.rows.iter().map(|row| row.label.chars().count()).max().unwrap_or(0);
    for (column, label) in summary.grid.columns.iter().enumerate() {
        if !label.is_empty() {
            lines.push(Line::styled(clean(label), theme::TITLE));
        }
        lines.extend(summary.grid.rows.iter().map(|row| row_line(row, column, width)));
    }
    lines.extend(summary.message.as_deref().map(|message| Line::styled(format!("  {}", clean(message)), style)));
    lines
}

/// `  grounded  passRate  0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79`.
fn row_line(row: &GridRow, column: usize, width: usize) -> Line<'static> {
    let value = row.values.get(column).map_or("", String::as_str);
    Line::from(vec![
        Span::raw(format!("  {:<width$}  ", clean(&row.label))),
        Span::styled(format!("{}  ", clean(&row.measure)), theme::DIM),
        Span::styled(clean(value), value_style(value)),
    ])
}

/// A value's style, by its gate's mark: `✓` pass, `✕` fail, `?` `!` `–` warning.
fn value_style(value: &str) -> Style {
    let marks =
        [(" ✓ ", theme::PASS), (" ✕ ", theme::FAIL), (" ? ", theme::WARN), (" ! ", theme::WARN), (" – ", theme::WARN)];
    marks.iter().find(|(mark, _)| value.contains(mark)).map_or(Style::new(), |(_, style)| *style)
}

/// A summary's mark: as a test's, `–` when not judged.
pub const fn summary_mark(status: SummaryStatus) -> (&'static str, Style) {
    match status {
        SummaryStatus::Passed => ("✓", theme::PASS),
        SummaryStatus::Failed => ("✕", theme::FAIL),
        SummaryStatus::AllowedFailure => ("⚠", theme::WARN),
        SummaryStatus::Partial => ("–", theme::DIM),
    }
}

#[cfg(test)]
#[path = "summary_view_tests.rs"]
mod tests;
