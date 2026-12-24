use ratatui::style::Style;

use super::{DIFF_LINES, diff_lines};
use crate::theme;

const DIFF: &str =
    "--- expected\n+++ actual\n@@ -1,3 +1,3 @@\n {\n-  \"role\": \"member\"\n+  \"role\": \"guest\"\n }\n";

#[test]
fn removed_lines_take_the_failure_colour_added_ones_the_pass_colour_and_heads_are_dimmed() {
    let lines = diff_lines(DIFF);
    let styled: Vec<(String, Style)> = lines.iter().map(|line| (line.to_string(), line.style)).collect();
    assert_eq!(styled[0], ("      --- expected".to_owned(), theme::DIM));
    assert_eq!(styled[2], ("      @@ -1,3 +1,3 @@".to_owned(), theme::DIM));
    assert_eq!(styled[3], ("       {".to_owned(), Style::new()));
    assert_eq!(styled[4], ("      -  \"role\": \"member\"".to_owned(), theme::FAIL));
    assert_eq!(styled[5], ("      +  \"role\": \"guest\"".to_owned(), theme::PASS));
}

#[test]
fn a_long_diff_is_cut_and_counts_the_rest() {
    let long = (0..DIFF_LINES + 3).map(|n| format!("+{n}")).collect::<Vec<_>>().join("\n");
    let lines = diff_lines(&long);
    assert_eq!(lines.len(), DIFF_LINES + 1);
    assert_eq!(lines[DIFF_LINES].to_string(), "      … 3 more lines");
}
