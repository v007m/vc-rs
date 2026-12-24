use ratatui::text::Line;
use vc_engine::{GridRow, SummaryGrid};

use super::{Fit, grid_table};
use crate::theme;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect::<String>().trim_end().to_owned()
}

fn row(label: &str, measure: &str, values: [&str; 2]) -> GridRow {
    let mut row = GridRow::default();
    (row.label, row.measure, row.values) = (label.into(), measure.into(), values.map(str::to_owned).to_vec());
    row
}

/// Two matrix cells, the second's head carrying an OSC sequence.
fn grid() -> SummaryGrid {
    let mut grid = SummaryGrid::default();
    grid.columns = vec!["model=gpt-6".into(), "model=\u{1b}]0;x".into()];
    grid.rows = vec![
        row("grounded", "n", ["40 rows · 119 samples"; 2]),
        row("", "passRate", ["0.93 [0.85, 0.97] ✓ ≥0.9", "0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79"]),
    ];
    grid
}

fn shown(grid: &SummaryGrid, fit: Fit) -> Option<Vec<String>> {
    grid_table(grid, fit).map(|lines| lines.iter().map(text).collect())
}

#[test]
fn the_cells_are_columns_side_by_side_when_they_fit_each_value_coloured_by_its_mark() {
    let lines = grid_table(&grid(), Fit { width: 86, first: 0 }).unwrap();
    let shown: Vec<String> = lines.iter().map(text).collect();
    assert_eq!(
        shown,
        [
            "                      model=gpt-6               model=·]0;x",
            "  grounded  n         40 rows · 119 samples     40 rows · 119 samples",
            "            passRate  0.93 [0.85, 0.97] ✓ ≥0.9  0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79",
        ]
    );
    assert!(lines.iter().all(|line| line.width() <= 86), "no line wraps");
    assert_eq!((lines[2].spans[2].style, lines[2].spans[3].style), (theme::PASS, theme::FAIL));
}

#[test]
fn a_narrower_pane_shows_the_cells_that_fit_and_scrolls_to_the_rest() {
    let first = shown(&grid(), Fit { width: 85, first: 0 }).unwrap();
    assert_eq!(first[0], "cells 1–1 of 2 · ←→");
    assert_eq!(first[1].trim(), "model=gpt-6");
    let second = shown(&grid(), Fit { width: 85, first: 1 }).unwrap();
    assert_eq!(
        second,
        [
            "cells 2–2 of 2 · ←→",
            "                      model=·]0;x",
            "  grounded  n         40 rows · 119 samples",
            "            passRate  0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79",
        ]
    );
    assert_eq!(shown(&grid(), Fit { width: 85, first: 9 }), Some(second), "past the last cell shows the last");
}

#[test]
fn too_narrow_for_one_cell_column_or_unmeasured_it_is_not_a_table() {
    assert_eq!(shown(&grid(), Fit { width: 45, first: 0 }), None);
    assert_eq!(shown(&grid(), Fit::default()), None);
}

#[test]
fn a_grid_without_a_matrix_has_no_head_row() {
    let mut plain = grid();
    plain.columns = vec![String::new()];
    let shown = shown(&plain, Fit { width: 80, first: 0 }).unwrap();
    assert_eq!(
        shown,
        ["  grounded  n         40 rows · 119 samples", "            passRate  0.93 [0.85, 0.97] ✓ ≥0.9"]
    );
}
