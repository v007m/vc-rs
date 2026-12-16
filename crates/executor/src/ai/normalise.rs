//! What every format shares (D1174): finish reasons, tool-call arguments, token counts and the
//! data of a streamed message.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{AiAnswer, AiMark, AiMismatch, AiStreamed, AiToolCall};

/// Each provider's finish reason that has a normalised name, and that name.
const FINISHES: [(&str, &str); 9] = [
    ("end_turn", "stop"),
    ("stop_sequence", "stop"),
    ("max_tokens", "length"),
    ("tool_use", "tool_calls"),
    ("max_output_tokens", "length"),
    ("STOP", "stop"),
    ("MAX_TOKENS", "length"),
    ("SAFETY", "content_filter"),
    ("RECITATION", "content_filter"),
];

/// `raw` as one of `stop`, `length`, `tool_calls` or `content_filter`, or as sent when it has no
/// normalised name.
pub fn finish(raw: &Value) -> Option<String> {
    let raw = raw.as_str()?;
    let named = FINISHES.iter().find(|(provider, _)| *provider == raw).map_or(raw, |(_, name)| name);
    Some(named.to_owned())
}

/// A tool call's arguments as an object: JSON text is parsed, empty text is `{}`, and text that
/// does not parse is kept as it is.
pub fn args(sent: &Value) -> Value {
    match sent {
        Value::Null => Value::Object(Map::new()),
        Value::String(text) if text.trim().is_empty() => Value::Object(Map::new()),
        Value::String(text) => serde_json::from_str(text).unwrap_or_else(|_| sent.clone()),
        other => other.clone(),
    }
}

/// The count at `pointer` in `value`, when it is a whole number.
pub fn count(value: &Value, pointer: &str) -> Option<u64> {
    value.pointer(pointer)?.as_u64()
}

/// The sum of the counts that are there; `None` when none is.
pub fn sum(counts: &[Option<u64>]) -> Option<u64> {
    counts.iter().flatten().copied().reduce(u64::saturating_add)
}

/// The text at `key` of `value`, when it is a string.
pub fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

/// A streamed message's data when it is a JSON object; `[DONE]` and data that is not JSON are not.
pub fn data(message: &Map<String, Value>) -> Option<&Value> {
    message.get("data").filter(|data| data.is_object())
}

/// Hands a message's [`data`] to the handler its `type` names in `events`; other data, or none,
/// carries nothing.
///
/// # Errors
///
/// The handler's mismatch.
pub fn typed<R>(
    read: &mut R,
    message: &Map<String, Value>,
    events: &[(&str, Handler<R>)],
) -> Result<AiMark, AiMismatch> {
    let Some(data) = data(message) else { return Ok(AiMark::Nothing) };
    let kind = data["type"].as_str().unwrap_or_default();
    events.iter().find(|(name, _)| *name == kind).map_or(Ok(AiMark::Nothing), |(_, handle)| handle(read, data))
}

/// The index at `key` of event `at`'s data, which names the part it adds to.
///
/// # Errors
///
/// A mismatch at that key when it is not a whole number.
pub fn index(data: &Value, (at, key): (usize, &str)) -> Result<u64, AiMismatch> {
    data[key].as_u64().ok_or_else(|| AiMismatch::new(format!("messages[{at}].data.{key}"), "the index of the part"))
}

/// What reads one kind of streamed event into `R`.
pub type Handler<R> = fn(&mut R, &Value) -> Result<AiMark, AiMismatch>;

/// A stream's answer so far, a message at a time.
pub trait StreamRead: Default {
    /// Takes in message `at`, and says what it carried.
    ///
    /// # Errors
    ///
    /// A mismatch when the message does not fit, or reports an error.
    fn message(&mut self, at: usize, message: &Map<String, Value>) -> Result<AiMark, AiMismatch>;
    /// The answer the messages made.
    ///
    /// # Errors
    ///
    /// A mismatch when they never made one.
    fn answer(self) -> Result<AiAnswer, AiMismatch>;
}

/// `messages` read in order by a fresh `R`.
///
/// # Errors
///
/// The first mismatch `R` finds.
pub fn streamed<R: StreamRead>(messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
    let mut read = R::default();
    let marks = messages.iter().enumerate().map(|(at, message)| read.message(at, message));
    let marks = marks.collect::<Result<Vec<_>, _>>()?;
    Ok(AiStreamed { answer: read.answer()?, marks })
}

/// A tool call streamed in pieces: its id and name, then its arguments' text.
#[derive(Debug, Default)]
pub struct Pieces {
    id: Option<String>,
    name: Option<String>,
    args: String,
}

impl Pieces {
    /// Takes the id and the name when `part` carries them, and adds `args` to the arguments.
    pub fn add(&mut self, part: (&Value, &Value), args: &Value) {
        let (id, name) = part;
        self.id = id.as_str().map(str::to_owned).or_else(|| self.id.take());
        self.name = name.as_str().filter(|name| !name.is_empty()).map(str::to_owned).or_else(|| self.name.take());
        self.args.push_str(args.as_str().unwrap_or_default());
    }
}

/// The calls streamed in pieces, in their index order.
///
/// # Errors
///
/// A mismatch at `path` when a call never got its name.
pub fn calls(pieces: BTreeMap<u64, Pieces>, path: &str) -> Result<Vec<AiToolCall>, AiMismatch> {
    let call = |pieces: Pieces| {
        let name = pieces.name.ok_or_else(|| AiMismatch::new(path, "a tool call's name"))?;
        Ok(AiToolCall { id: pieces.id, name, args: args(&Value::String(pieces.args)) })
    };
    pieces.into_values().map(call).collect()
}

#[cfg(test)]
#[path = "normalise_tests.rs"]
mod tests;
