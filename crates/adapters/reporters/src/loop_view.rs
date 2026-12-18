//! A looped call in text (D1368, D1383): its loop line, `chat  3 turns · 2 tool calls
//! (lookupOrder, cancelOrder) · answered · 2.1s · $0.0012`, and, when asked, its transcript under
//! it, one row a line, as `vc_model` words them. The console paints the parts; `JUnit` keeps them
//! plain.

use std::fmt::Write as _;

use vc_model::{Transcript, TranscriptRow};

use crate::text;

/// The width a row's text is padded to, so the numbers after it line up.
const TEXT_WIDTH: usize = 56;

/// What a piece of the block is, for a painter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The loop line's numbers, and a row's.
    Quiet,
    /// A tool call that got an error result.
    Failed,
    /// Anything else.
    Plain,
}

/// How the block's parts are shown: painted on a terminal, plain elsewhere.
pub type Paint<'a> = &'a dyn Fn(Part, &str) -> String;

/// `transcript`'s loop line, headed by `action`, and with `rows` its rows under it, each line
/// starting with `indent`.
pub fn block(action: &str, transcript: &Transcript, (rows, indent, paint): (bool, &str, Paint<'_>)) -> String {
    let head = text::sanitize(action);
    let mut out = format!("{indent}{head}  {}\n", paint(Part::Quiet, &transcript.headline()));
    if !rows {
        return out;
    }
    let shown = transcript.rows();
    for row in &shown.rows {
        let _ = writeln!(out, "{indent}  {}", line(row, paint).trim_end());
    }
    if shown.more > 0 {
        let _ =
            writeln!(out, "{indent}  {}", paint(Part::Quiet, &format!("… {}", text::count(shown.more, "more turn"))));
    }
    out
}

/// ` 1 assistant  → lookupOrder {"orderId":"4411"}   812ms · 210/18 tok`.
fn line(row: &TranscriptRow, paint: Paint<'_>) -> String {
    let turn = row.turn.map(|turn| turn.to_string()).unwrap_or_default();
    let said = format!("{turn:>2} {:<10} {:<TEXT_WIDTH$}", row.speaker.key(), row.text);
    let said = paint(if row.failed { Part::Failed } else { Part::Plain }, &said);
    format!("{said}  {}", paint(Part::Quiet, &row.meta))
}

#[cfg(test)]
#[path = "loop_view_tests.rs"]
mod tests;
