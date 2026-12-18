//! A conversation in words (D1368, D1383): its loop line and its rows, worded once for the
//! console, `JUnit`, and the TUI. Each text is one line, cut at [`TEXT_CHARS`] characters; at most
//! [`SHOWN_TURNS`] turns are shown.

use std::time::Duration;

use serde_json::Value;

use crate::{ToolRecord, Transcript, TranscriptTurn, one_line};

/// The most characters of a text a row shows.
pub const TEXT_CHARS: usize = 200;

/// The most turns the rows show.
pub const SHOWN_TURNS: usize = 20;

/// Who speaks in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Speaker {
    /// The opening, or a simulated user's reply.
    User,
    /// The model.
    Assistant,
    /// A tool's result.
    Tool,
}

impl Speaker {
    /// The word a row shows.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
        }
    }
}

/// One row of a transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TranscriptRow {
    /// The model turn, from 1, on the model's own rows.
    pub turn: Option<usize>,
    pub speaker: Speaker,
    /// What was said, on one line and cut.
    pub text: String,
    /// Its numbers: `812ms · 210/18 tok · $0.0004 · stop`, or a tool's entry.
    pub meta: String,
    /// A tool call that got an error result.
    pub failed: bool,
}

/// The rows of a transcript, and how many turns were left out past [`SHOWN_TURNS`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct TranscriptRows {
    pub rows: Vec<TranscriptRow>,
    pub more: usize,
}

impl Transcript {
    /// `3 turns · 2 tool calls (lookupOrder, cancelOrder) · answered · 2.1s · $0.0012`: the tools
    /// named once each, in the order first called; the cost only when every turn was priced.
    #[must_use]
    pub fn headline(&self) -> String {
        let calls = self.tool_calls();
        let mut tools = format!("{calls} tool call{}", if calls == 1 { "" } else { "s" });
        let mut names: Vec<&str> = Vec::new();
        for tool in self.turns.iter().flat_map(|turn| &turn.tools) {
            if !names.contains(&tool.name.as_str()) {
                names.push(&tool.name);
            }
        }
        if !names.is_empty() {
            tools = format!("{tools} ({})", one_line(&names.join(", ")));
        }
        let turns = format!("{} turn{}", self.turns.len(), if self.turns.len() == 1 { "" } else { "s" });
        let mut parts = vec![turns, tools, self.stopped.key().to_owned(), duration_text(ms(self.elapsed_ms))];
        parts.extend(self.cost.as_ref().and_then(serde_json::Number::as_f64).map(usd_text));
        parts.join(" · ")
    }

    /// The opening, then each turn: the model's row and one row per tool it called, and a
    /// simulated user's reply.
    #[must_use]
    pub fn rows(&self) -> TranscriptRows {
        let mut rows = Vec::new();
        if let Some(opening) = self.opening.as_deref().filter(|text| !text.is_empty()) {
            rows.push(row(None, Speaker::User, cut(opening)));
        }
        for (at, turn) in self.turns.iter().take(SHOWN_TURNS).enumerate() {
            rows.push(TranscriptRow { meta: turn_meta(turn), ..row(Some(at + 1), Speaker::Assistant, said(turn)) });
            rows.extend(turn.tools.iter().map(tool_row));
            rows.extend(turn.user.as_ref().map(|user| row(None, Speaker::User, cut(&user.text))));
        }
        TranscriptRows { rows, more: self.turns.len().saturating_sub(SHOWN_TURNS) }
    }
}

const fn row(turn: Option<usize>, speaker: Speaker, text: String) -> TranscriptRow {
    TranscriptRow { turn, speaker, text, meta: String::new(), failed: false }
}

/// The model's text, then `→ name {args}` for each tool it called.
fn said(turn: &TranscriptTurn) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !turn.text.is_empty() {
        parts.push(turn.text.clone());
    }
    parts.extend(turn.tools.iter().map(|tool| format!("→ {} {}", tool.name, compact(&tool.args))));
    cut(&parts.join("  "))
}

/// `812ms · 210/18 tok · $0.0004 · stop`: the time, the tokens in and out when told, the cost
/// when priced, and the finish reason of a turn that called no tool.
fn turn_meta(turn: &TranscriptTurn) -> String {
    let mut parts = vec![duration_text(ms(turn.elapsed_ms))];
    let tokens = |key: &str| turn.usage.get(key).and_then(Value::as_u64);
    if let (Some(input), Some(output)) = (tokens("inputTokens"), tokens("outputTokens")) {
        parts.push(format!("{input}/{output} tok"));
    }
    parts.extend(turn.cost.as_ref().and_then(serde_json::Number::as_f64).map(usd_text));
    parts.extend(turn.finish_reason.as_ref().filter(|_| turn.tools.is_empty()).map(|reason| cut(reason)));
    parts.join(" · ")
}

/// `lookupOrder ← {…}`, or `sendEmail ✕ unknown tool sendEmail`; its entry's kind as its meta.
fn tool_row(tool: &ToolRecord) -> TranscriptRow {
    let text = tool.error.as_ref().map_or_else(
        || format!("{} ← {}", tool.name, compact(&tool.result)),
        |error| format!("{} ✕ {error}", tool.name),
    );
    let meta = tool.kind.map_or("no entry", crate::ToolKind::key).to_owned();
    TranscriptRow { meta, failed: tool.error.is_some(), ..row(None, Speaker::Tool, cut(&text)) }
}

/// A value on one line: a string as it is, anything else as compact JSON.
fn compact(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// `text` on one line, cut at [`TEXT_CHARS`] characters with `…`.
fn cut(text: &str) -> String {
    let line = one_line(text);
    if line.chars().nth(TEXT_CHARS).is_none() {
        return line.into_owned();
    }
    let kept: String = line.chars().take(TEXT_CHARS).collect();
    format!("{kept}…")
}

const fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// A duration as people read it: `840ms`, `6.4s`, `2m 5s`.
#[must_use]
pub fn duration_text(time: Duration) -> String {
    let millis = time.as_millis();
    match millis {
        0..1_000 => format!("{millis}ms"),
        1_000..60_000 => format!("{}.{}s", millis / 1_000, millis % 1_000 / 100),
        _ => format!("{}m {}s", millis / 60_000, millis % 60_000 / 1_000),
    }
}

/// `$0.0213`; `<$0.0001` for a cost too small to show in four places.
#[must_use]
pub fn usd_text(cost: f64) -> String {
    if cost > 0.0 && cost < 0.000_05 { "<$0.0001".to_owned() } else { format!("${cost:.4}") }
}

/// `picodollars` in USD, read from its exact decimal: `1.5e-5` for `15_000_000`.
#[must_use]
pub fn picodollars_usd(picodollars: u64) -> f64 {
    const PER_USD: u64 = 1_000_000_000_000;
    format!("{}.{:012}", picodollars / PER_USD, picodollars % PER_USD).parse().unwrap_or(0.0)
}

#[cfg(test)]
#[path = "transcript_text_tests.rs"]
mod tests;
