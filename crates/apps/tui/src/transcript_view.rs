//! A looped call's conversation in the Run tab's detail pane (D1368, D1384): its loop line with
//! the stop word coloured, then its rows, as the console words them. A tool's row is cut to one
//! line until Enter opens every tool row in full.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use vc_engine::{Speaker, Stopped, TranscriptRow};

use crate::run_model::ConversationLine;
use crate::theme::{self, clean};

/// The most characters a closed tool row shows.
pub const CLOSED_CHARS: usize = 60;

/// The conversation's lines: `Conversation · chat`, its loop line, then its rows; `open` shows
/// each tool row whole.
pub fn conversation_lines(conversation: &ConversationLine, open: bool) -> Vec<Line<'static>> {
    let transcript = &conversation.transcript;
    let stopped = transcript.stopped.key();
    let headline = transcript.headline();
    let (before, after) = headline.split_once(&format!(" · {stopped}")).unwrap_or((&headline, ""));
    let mut lines = vec![
        Line::styled(format!("Conversation · {}", clean(&conversation.action)), theme::TITLE),
        Line::from(vec![
            Span::styled(clean(before), theme::DIM),
            Span::styled(format!(" · {stopped}"), stop_style(transcript.stopped)),
            Span::styled(clean(after), theme::DIM),
        ]),
    ];
    let rows = transcript.rows();
    lines.extend(rows.rows.iter().map(|row| row_line(row, open)));
    if rows.more > 0 {
        lines.push(Line::styled(format!("  … {} more turns", rows.more), theme::DIM));
    }
    lines
}

/// `  1 assistant  → lookupOrder {…}  812ms · 210/18 tok`.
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
