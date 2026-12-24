//! A looped call's conversation (D1368, D1570, D1590): in the Test view, its loop line with the
//! stop word coloured, then its rows as the console words them, each tool row cut to one line;
//! and the Transcript view `t` opens over it, where `enter` opens the chosen tool row's arguments
//! and result as pretty JSON.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use serde_json::Value;
use vc_engine::{Speaker, Stopped, ToolRecord, TranscriptRow};

use crate::run_model::ConversationLine;
use crate::theme::{self, clean};
use crate::transcript_model::{TranscriptCursor, rows_with_tools};

/// The most characters a closed tool row shows.
pub const CLOSED_CHARS: usize = 60;
/// The indent of an open tool row's arguments and result.
const OPEN_INDENT: &str = "      ";

/// The conversation's lines in the Test view: `Conversation · chat`, its loop line, then its
/// rows, each tool row cut to one line.
pub fn conversation_lines(conversation: &ConversationLine) -> Vec<Line<'static>> {
    let transcript = &conversation.transcript;
    let mut lines = vec![Line::styled(format!("Conversation · {}", clean(&conversation.action)), theme::TITLE)];
    lines.push(loop_line(conversation));
    let rows = transcript.rows();
    lines.extend(rows.rows.iter().map(|row| row_line(row, false)));
    lines.extend(more(rows.more));
    lines
}

/// The Transcript view of `conversation` at `cursor`, and the line its chosen row is on.
pub fn transcript_pane(conversation: &ConversationLine, cursor: &TranscriptCursor) -> (Paragraph<'static>, usize) {
    let mut lines = vec![loop_line(conversation), Line::default()];
    let mut chosen = 0;
    for (at, (row, tool)) in rows_with_tools(&conversation.transcript).iter().enumerate() {
        let open = cursor.open.contains(&at);
        let line = row_line(row, open);
        if at == cursor.row {
            chosen = lines.len();
            lines.push(line.style(theme::SELECTED));
        } else {
            lines.push(line);
        }
        lines.extend(tool.filter(|_| open).map(opened).unwrap_or_default());
    }
    lines.extend(more(conversation.transcript.rows().more));
    let title = format!("Conversation · {}", clean(&conversation.action));
    (Paragraph::new(lines).block(theme::pane(&title)), chosen)
}

/// `2 turns · 2 tool calls (findOrder) · max · 1.3s`, the stop word coloured.
fn loop_line(conversation: &ConversationLine) -> Line<'static> {
    let transcript = &conversation.transcript;
    let stopped = transcript.stopped.key();
    let headline = transcript.headline();
    let (before, after) = headline.split_once(&format!(" · {stopped}")).unwrap_or((&headline, ""));
    Line::from(vec![
        Span::styled(clean(before), theme::DIM),
        Span::styled(format!(" · {stopped}"), stop_style(transcript.stopped)),
        Span::styled(clean(after), theme::DIM),
    ])
}

/// `  … 4 more turns` when the transcript has turns past those shown.
fn more(more: usize) -> Option<Line<'static>> {
    (more > 0).then(|| Line::styled(format!("  … {more} more turns"), theme::DIM))
}

/// An open tool row's arguments and result, or its error, as pretty JSON.
fn opened(tool: &ToolRecord) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(format!("{OPEN_INDENT}arguments"), theme::DIM)];
    lines.extend(pretty(&tool.args));
    if let Some(error) = &tool.error {
        lines.push(Line::styled(format!("{OPEN_INDENT}error {}", clean(error)), theme::FAIL));
        return lines;
    }
    lines.push(Line::styled(format!("{OPEN_INDENT}result"), theme::DIM));
    lines.extend(pretty(&tool.result));
    lines
}

/// `value` as pretty JSON, a line each, indented and cleaned; a string as its text.
fn pretty(value: &Value) -> Vec<Line<'static>> {
    let text = value.as_str().map_or_else(|| serde_json::to_string_pretty(value).unwrap_or_default(), str::to_owned);
    text.lines().map(|line| Line::raw(format!("{OPEN_INDENT}  {}", clean(line)))).collect()
}

/// `  1 assistant  → lookupOrder {…}  812ms · 210/18 tok`, a tool row cut unless `open`.
fn row_line(row: &TranscriptRow, open: bool) -> Line<'static> {
    let turn = row.turn.map_or_else(|| "   ".to_owned(), |turn| format!("{turn:>3}"));
    let text = if row.speaker == Speaker::Tool && !open { closed(&row.text) } else { clean(&row.text) };
    let style = if row.failed { theme::FAIL } else { Style::new() };
    Line::from(vec![
        Span::styled(format!("{turn} {:<10} ", row.speaker.key()), theme::DIM),
        Span::styled(text, style),
        Span::styled(format!("  {}", clean(&row.meta)), theme::DIM),
    ])
}

/// `text` cut to [`CLOSED_CHARS`] characters, with `…` when cut.
fn closed(text: &str) -> String {
    let text = clean(text);
    if text.chars().count() <= CLOSED_CHARS {
        return text;
    }
    let cut: String = text.chars().take(CLOSED_CHARS).collect();
    format!("{cut}…")
}

/// The stop word's colour: a natural end passes, a cap warns, `max` and an error fail.
const fn stop_style(stopped: Stopped) -> Style {
    match stopped {
        Stopped::Answered | Stopped::Until | Stopped::User => theme::PASS,
        Stopped::Turns => theme::WARN,
        _ => theme::FAIL,
    }
}

#[cfg(test)]
#[path = "transcript_view_tests.rs"]
mod tests;
