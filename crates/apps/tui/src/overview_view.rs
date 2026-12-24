//! The Run tab's Overview (D1571, D1588): before a test is chosen in a finished run, its totals,
//! the `judges:`, `plugin scores:` and `paraphrases:` lines as the console words them, a table of
//! tags for each namespace, then each summary under its test.

use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use vc_engine::{RunReport, TagRollup, TagRow};

use crate::grid_view::Fit;
use crate::run_model::{RunModel, SummaryLine};
use crate::run_view::counts;
use crate::summary_view::summary_lines;
use crate::theme::{self, clean};

/// The Overview of `model`'s run, which ended as `report`, drawn `width` columns wide.
pub fn overview_pane(model: &RunModel, report: &RunReport, width: u16) -> Paragraph<'static> {
    let mut lines = totals(model, &report.tallies, report.generated.then_some(report.seed));
    for rollup in &report.rollups {
        lines.push(Line::default());
        lines.extend(tag_table(rollup));
    }
    for summary in &model.summaries {
        lines.push(Line::default());
        lines.extend(summarised(summary, Fit { width: usize::from(width), first: 0 }));
    }
    lines.push(Line::default());
    lines.push(Line::styled("Choose a test with ↑↓, or open it with ⏎.", theme::DIM));
    Paragraph::new(lines).block(theme::pane("Overview")).wrap(Wrap { trim: false })
}

/// `3 of 3 instances  ✓ 2  ✕ 1  – 1`, `3 requests · seed 42` when the run drew from its seed,
/// then the totals lines.
fn totals(model: &RunModel, tallies: &[String], seed: Option<u64>) -> Vec<Line<'static>> {
    let head = Span::raw(format!("{} of {} instances ", model.finished(), model.planned));
    let mut sent = vec![format!("{} requests", model.sent)];
    sent.extend(seed.map(|seed| format!("seed {seed}")));
    let mut lines = vec![
        Line::from(std::iter::once(head).chain(counts(&model.totals, false)).collect::<Vec<_>>()),
        Line::styled(sent.join(" · "), theme::DIM),
    ];
    lines.extend(tallies.iter().map(|tally| Line::raw(clean(tally))));
    lines
}

/// The namespace's tags as a table: `tag  title  tests  instances  results`, a row a tag.
pub fn tag_table(rollup: &TagRollup) -> Vec<Line<'static>> {
    let title = Line::styled(format!("Tags · {}", clean(&rollup.namespace)), theme::TITLE);
    if rollup.rows.is_empty() {
        return vec![title, Line::styled("no test has a tag in it", theme::DIM)];
    }
    let cells: Vec<[String; 5]> = rollup.rows.iter().map(tag_cells).collect();
    let head = ["tag", "title", "tests", "instances", "results"].map(str::to_owned);
    let widths: [usize; 4] = std::array::from_fn(|at| {
        cells.iter().chain([&head]).map(|row| row[at].chars().count()).max().unwrap_or_default()
    });
    let line = |row: &[String; 5]| {
        let padded: Vec<String> = widths.iter().zip(row).map(|(width, cell)| format!("{cell:<width$}")).collect();
        format!("{}  {}", padded.join("  "), row[4]).trim_end().to_owned()
    };
    let rows = cells.iter().map(|row| Line::raw(line(row)));
    [title, Line::styled(line(&head), theme::DIM)].into_iter().chain(rows).collect()
}

/// A tag's cells: its tag, title, tests, instances and results, each cleaned.
fn tag_cells(row: &TagRow) -> [String; 5] {
    let title = row.title.as_deref().map(clean).unwrap_or_default();
    [clean(&row.tag), title, row.tests.to_string(), row.instances().to_string(), row.totals.summary()]
}

/// The summarised test's ID, then its summary.
fn summarised(summary: &SummaryLine, fit: Fit) -> Vec<Line<'static>> {
    std::iter::once(Line::styled(clean(&summary.test), theme::TITLE)).chain(summary_lines(summary, fit)).collect()
}

#[cfg(test)]
#[path = "overview_view_tests.rs"]
mod tests;
