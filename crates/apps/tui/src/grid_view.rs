//! A summary's grid as a table (D1569, D1589): the label and measure on the left, then a column a
//! matrix cell, as many as the pane has room for from the first one shown; `←→` scroll them. When
//! not even one cell column fits, the summary is stacked cell after cell instead.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use vc_engine::SummaryGrid;

use crate::summary_view::value_style;
use crate::theme::{self, clean};

/// The gap between two columns.
const GAP: usize = 2;
/// The indent of every row.
const INDENT: usize = 2;

/// Where a grid is drawn: the columns of room, and the first cell column shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fit {
    /// Characters of room; zero stacks the grid.
    pub width: usize,
    /// The first cell column shown.
    pub first: usize,
}

/// A matrix cell's column: its head, its value a row, and its width.
struct Column {
    head: String,
    values: Vec<String>,
    width: usize,
}

/// A grid's text, cleaned: the statistics' labels and measures, and the cell columns.
struct Cells {
    labels: Vec<String>,
    measures: Vec<String>,
    columns: Vec<Column>,
}

impl Cells {
    fn of(grid: &SummaryGrid) -> Self {
        let labels = grid.rows.iter().map(|row| clean(&row.label)).collect();
        let measures = grid.rows.iter().map(|row| clean(&row.measure)).collect();
        let column = |(at, head): (usize, &String)| {
            let values: Vec<String> =
                grid.rows.iter().map(|row| row.values.get(at).map(|value| clean(value)).unwrap_or_default()).collect();
            let head = clean(head);
            let width = widest(&values).max(head.chars().count());
            Column { head, values, width }
        };
        Self { labels, measures, columns: grid.columns.iter().enumerate().map(column).collect() }
    }

    /// The width of the label and measure columns together, the indent and gaps included.
    fn lead(&self) -> usize {
        INDENT + widest(&self.labels) + GAP + widest(&self.measures) + GAP
    }

    /// The cell columns from `first` that fit in `width`, a gap between two.
    fn shown(&self, Fit { width, first }: Fit) -> &[Column] {
        let rest = self.columns.get(first..).unwrap_or_default();
        let mut used = self.lead();
        let fitting = rest.iter().take_while(|column| {
            let fits = used + column.width <= width;
            used += column.width + GAP;
            fits
        });
        rest.get(..fitting.count()).unwrap_or_default()
    }
}

/// The widest of `texts`, in characters.
fn widest(texts: &[String]) -> usize {
    texts.iter().map(|text| text.chars().count()).max().unwrap_or_default()
}

/// `fit` with its first cell column at most the last of `columns`.
pub fn clamped(fit: Fit, columns: usize) -> Fit {
    Fit { first: fit.first.min(columns.saturating_sub(1)), ..fit }
}

/// The grid as a table from `fit.first`: `cells 2–3 of 5 · ←→` when some are out of view, a
/// head row of cell labels when it has a matrix, then a row a statistic; `None` when not one
/// cell column fits.
pub fn grid_table(grid: &SummaryGrid, fit: Fit) -> Option<Vec<Line<'static>>> {
    let cells = Cells::of(grid);
    let fit = clamped(fit, cells.columns.len());
    let shown = cells.shown(fit);
    if shown.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    if shown.len() < cells.columns.len() {
        let place = format!("cells {}–{} of {} · ←→", fit.first + 1, fit.first + shown.len(), cells.columns.len());
        lines.push(Line::styled(place, theme::DIM));
    }
    if shown.iter().any(|column| !column.head.is_empty()) {
        let heads = shown.iter().enumerate().map(|(at, column)| (at, column.head.clone(), column.width));
        let lead = Span::raw(" ".repeat(cells.lead()));
        lines.push(Line::from(std::iter::once(lead).chain(heads.map(cell(|_| theme::TITLE))).collect::<Vec<_>>()));
    }
    lines.extend((0..cells.labels.len()).map(|row| row_line(&cells, row, shown)));
    Some(lines)
}

/// Statistic `row` over the cell columns `shown`.
fn row_line(cells: &Cells, row: usize, shown: &[Column]) -> Line<'static> {
    let (label, measure) = (widest(&cells.labels), widest(&cells.measures));
    let text = |texts: &[String]| texts.get(row).cloned().unwrap_or_default();
    let gap = " ".repeat(GAP);
    let mut spans = vec![
        Span::raw(format!("{}{:<label$}{gap}", " ".repeat(INDENT), text(&cells.labels))),
        Span::styled(format!("{:<measure$}{gap}", text(&cells.measures)), theme::DIM),
    ];
    let values = shown.iter().enumerate().map(|(at, column)| (at, text(&column.values), column.width));
    spans.extend(values.map(cell(value_style)));
    Line::from(spans)
}

/// A cell's span, styled by `style`: its text padded to its column's width, after a gap unless
/// it is the first column shown.
fn cell(style: impl Fn(&str) -> Style) -> impl Fn((usize, String, usize)) -> Span<'static> {
    move |(at, text, width)| {
        let gap = if at == 0 { "" } else { "  " };
        let span_style = style(&text);
        Span::styled(format!("{gap}{text:<width$}"), span_style)
    }
}

#[cfg(test)]
#[path = "grid_view_tests.rs"]
mod tests;
