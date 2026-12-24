use ratatui::text::Line;
use vc_engine::{GridRow, SummaryGrid, SummaryStatus};

use super::summary_lines;
use crate::grid_view::Fit;
use crate::run_model::SummaryLine;
use crate::theme;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

fn row(label: &str, measure: &str, values: [&str; 2]) -> GridRow {
    let mut row = GridRow::default();
    (row.label, row.measure, row.values) = (label.into(), measure.into(), values.map(str::to_owned).to_vec());
    row
}

fn failed() -> SummaryLine {
    let mut grid = SummaryGrid::default();
    grid.head = "2 cells · 240 instances".into();
    grid.columns = vec!["model=gpt-6".into(), "model=\u{1b}]0;x".into()];
    grid.rows = vec![
        row("grounded", "n", ["40 rows · 119 samples"; 2]),
        row("", "passRate", ["0.93 [0.85, 0.97] ✓ ≥0.9", "0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79"]),
    ];
    SummaryLine {
        test: "support.answers#answersRefunds".into(),
        status: SummaryStatus::Failed,
        grid,
        message: Some("summary.scores.grounded.passRate (model=…): got 0.79 (V5150)".into()),
    }
}

#[test]
fn shows_each_cell_in_turn_with_its_marks_coloured_and_why_it_failed() {
    let lines = summary_lines(&failed(), Fit::default());
    let shown: Vec<String> = lines.iter().map(text).collect();
    assert_eq!(
        shown,
        [
            "✕ summary  2 cells · 240 instances",
            "model=gpt-6",
            "  grounded  n  40 rows · 119 samples",
            "            passRate  0.93 [0.85, 0.97] ✓ ≥0.9",
            "model=·]0;x",
            "  grounded  n  40 rows · 119 samples",
            "            passRate  0.88 [0.79, 0.97] ✕ ≥0.9 at lower 0.79",
            "  summary.scores.grounded.passRate (model=…): got 0.79 (V5150)",
        ]
    );
    assert_eq!(lines[3].spans[2].style, theme::PASS);
    assert_eq!(lines[6].spans[2].style, theme::FAIL);
}

#[test]
fn a_summary_without_a_matrix_has_no_cell_heading_and_a_passed_one_no_message() {
    let mut passed = failed();
    passed.status = SummaryStatus::Passed;
    passed.message = None;
    passed.grid.columns = vec![String::new()];
    passed.grid.rows.iter_mut().for_each(|row| row.values.truncate(1));
    let shown: Vec<String> = summary_lines(&passed, Fit::default()).iter().map(text).collect();
    assert_eq!(shown.len(), 3, "{shown:?}");
    assert!(shown[0].starts_with("✓ summary"));
}
