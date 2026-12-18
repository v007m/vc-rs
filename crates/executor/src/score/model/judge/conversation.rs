//! The `conversation` input (D1475, D1527): a text as it is, or a list of messages read into rows
//! through the subject api's format ([`AiTurns::lines`]) or, without one, as `{role, content}`
//! items. The last [`MAX_ROWS`] rows are kept, each cut to [`MAX_ROW_CHARS`] characters and all
//! within [`MAX_BYTES`], with `… N earlier rows` first when any are left out.

use serde_json::Value;

use crate::ai::{AiTurns, Line, generic_lines, line_text};

/// The most rows a judge reads.
pub const MAX_ROWS: usize = 200;
/// The most characters of one row.
pub const MAX_ROW_CHARS: usize = 2000;
/// The most bytes of every row kept, with their line breaks.
pub const MAX_BYTES: usize = 64 * 1024;

/// `value`, the entry's `conversation`, as the text a judge reads.
///
/// # Errors
///
/// When `value` is neither a text nor a list, or the list has no row to read.
pub fn text(value: &Value, turns: Option<&dyn AiTurns>) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Array(items) => {
            let lines = turns.map_or_else(|| generic_lines(items), |turns| turns.lines(items));
            if lines.is_empty() {
                return Err("`conversation` holds no message a judge can read".to_owned());
            }
            Ok(bounded(&lines))
        }
        _ => Err("`conversation` is not a list of messages or a text".to_owned()),
    }
}

/// The rows within the limits, the latest kept.
fn bounded(lines: &[Line]) -> String {
    let rows: Vec<String> = lines.iter().map(|line| cut(&line_text(line))).collect();
    let mut total = 0;
    let mut start = rows.len();
    for (at, row) in rows.iter().enumerate().rev().take(MAX_ROWS) {
        total += row.len() + 1;
        if total > MAX_BYTES {
            break;
        }
        start = at;
    }
    let earlier = (start > 0).then(|| format!("… {start} earlier rows"));
    earlier.into_iter().chain(rows.into_iter().skip(start)).collect::<Vec<_>>().join("\n")
}

/// `row`, cut to [`MAX_ROW_CHARS`] characters with `…` after.
fn cut(row: &str) -> String {
    match row.char_indices().nth(MAX_ROW_CHARS) {
        Some((at, _)) => format!("{}…", row.get(..at).unwrap_or_default()),
        None => row.to_owned(),
    }
}

#[cfg(test)]
#[path = "conversation_tests.rs"]
mod tests;
