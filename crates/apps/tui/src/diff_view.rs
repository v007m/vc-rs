//! A failed check's diff (D1566): the unified diff of the expected and actual JSON the executor
//! makes (`CheckResult.diff`), each line coloured by its sign.

use ratatui::style::Style;
use ratatui::text::Line;

use crate::theme::{self, clean};

/// The most lines of a diff the Test view shows; the rest are counted.
pub const DIFF_LINES: usize = 40;

/// `diff`'s lines, indented under its check: `-` expected in the failure colour, `+` actual in
/// the pass colour, the hunk heads dimmed; cut at [`DIFF_LINES`].
pub fn diff_lines(diff: &str) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> =
        diff.lines().take(DIFF_LINES).map(|line| Line::styled(format!("      {}", clean(line)), sign(line))).collect();
    let more = diff.lines().count().saturating_sub(DIFF_LINES);
    if more > 0 {
        lines.push(Line::styled(format!("      … {more} more lines"), theme::DIM));
    }
    lines
}

/// The style of a diff line by its first character.
fn sign(line: &str) -> Style {
    if line.starts_with("@@") || line.starts_with("---") || line.starts_with("+++") {
        return theme::DIM;
    }
    match line.chars().next() {
        Some('-') => theme::FAIL,
        Some('+') => theme::PASS,
        _ => Style::new(),
    }
}

#[cfg(test)]
#[path = "diff_view_tests.rs"]
mod tests;
