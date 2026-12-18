//! A conversation as the rows a judge reads (D1475): `user: …`, `assistant: …`,
//! `assistant → lookupOrder {"orderId":"4411"}` and `tool lookupOrder: …`. Each format's
//! [`AiTurns::lines`](super::AiTurns::lines) reads its own shape into them; [`generic`] reads a
//! list of `{role, content}` with text content.

use std::collections::HashMap;

use serde_json::Value;
use vc_model::Speaker;

use super::text_of;

/// One row: who speaks, and the rest of the row after the speaker's word, its separator first.
pub type Line = (Speaker, String);

/// The roles that speak in a row; any other, such as `system`, is left out.
const SPEAKERS: [(&str, Speaker); 3] =
    [("user", Speaker::User), ("assistant", Speaker::Assistant), ("model", Speaker::Assistant)];

/// The row `role` says `text` in: `user`, or `assistant` (`model` in Gemini); `None` for any
/// other role, such as `system`, or a blank text.
pub fn said(role: &str, text: &str) -> Option<Line> {
    let (_, speaker) = SPEAKERS.iter().find(|(word, _)| *word == role)?;
    (!text.trim().is_empty()).then(|| (*speaker, format!(": {}", text.trim())))
}

/// The row of the model's call of `name` with `args`.
pub fn called(name: &str, args: &Value) -> Line {
    (Speaker::Assistant, format!(" → {name} {}", compact(args)))
}

/// The row of `name`'s `result`; `tool: …` when the tool is not known.
pub fn answered(name: Option<&str>, result: &Value) -> Line {
    let named = name.map(|name| format!(" {name}")).unwrap_or_default();
    (Speaker::Tool, format!("{named}: {}", compact(result)))
}

/// The row as text: `user: hello`.
pub fn row((speaker, rest): &Line) -> String {
    format!("{}{rest}", speaker.key())
}

/// The rows of a list of `{role, content}` whose content is text or text parts.
pub fn generic(items: &[Value]) -> Vec<Line> {
    let line = |item: &Value| said(item["role"].as_str()?, &text_of(&item["content"])?);
    items.iter().filter_map(line).collect()
}

/// A string as it is, any other value as compact JSON.
fn compact(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// The tools the model called so far, by call id, so a result names its tool.
#[derive(Default)]
pub struct Names(HashMap<String, String>);

impl Names {
    /// Notes that the call `id` is of `name`.
    pub fn add(&mut self, id: &Value, name: &str) {
        if let Some(id) = id.as_str() {
            drop(self.0.insert(id.to_owned(), name.to_owned()));
        }
    }

    /// The tool the call `id` is of; the id itself when no call had it, and `None` without one.
    pub fn of<'s>(&'s self, id: &'s Value) -> Option<&'s str> {
        let id = id.as_str()?;
        Some(self.0.get(id).map_or(id, String::as_str))
    }
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
