//! The fake simulated user (E8b, D1371): a request whose system text opens as every simulated
//! user's prompt does is answered with the next line of a `[[mock-user: a | b | ###STOP###]]`
//! marker in it, the next being the one after the replies it already wrote (its `assistant`
//! turns); past the last line, or with no marker, it answers `###STOP###`.

use serde_json::Value;

use super::llm::text;

/// How every simulated user's system text opens (the executor's version 1 template).
const OPENING: &str = "You are playing a user";

/// The marker a scenario carries to script the user's lines, `|` apart.
const MARKER: &str = "[[mock-user:";

/// What the user writes once its lines run out: the default stop word.
const STOP: &str = "###STOP###";

/// The user's next line when `messages` hold a simulated user's prompt; `None` otherwise.
pub fn said(messages: &[Value]) -> Option<String> {
    let system = messages.iter().find(|message| message["role"] == "system")?;
    let system = text(&system["content"]);
    if !system.trim_start().starts_with(OPENING) {
        return None;
    }
    let written = messages.iter().filter(|message| message["role"] == "assistant").count();
    let lines = system.split_once(MARKER).and_then(|(_, rest)| rest.split_once("]]")).map(|(lines, _)| lines);
    let line = lines.and_then(|lines| lines.split('|').map(str::trim).nth(written));
    Some(line.unwrap_or(STOP).to_owned())
}
