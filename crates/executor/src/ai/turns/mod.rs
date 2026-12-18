//! How a conversing format carries a conversation on (D1350, D1351, D1353): one [`AiTurns`] per
//! format, found through [`AiFormat::turns`](super::AiFormat::turns), which reads the
//! conversation a request sent, writes the model's turn and the replies in the provider's shape,
//! and puts the longer conversation back in the body. Pure, like the formats.

mod anthropic;
mod gemini;
mod lines;
mod openai_chat;
mod openai_responses;

use std::fmt;

use serde_json::{Value, json};

use super::{AiAnswer, AiMismatch};

pub use anthropic::AnthropicTurns;
pub use gemini::GeminiTurns;
pub use lines::{Line, generic as generic_lines, row as line_text};
pub use openai_chat::OpenaiChatTurns;
pub use openai_responses::OpenaiResponsesTurns;

/// Writes one provider's conversation.
pub trait AiTurns: fmt::Debug + Send + Sync {
    /// The conversation `sent`, a request body, holds: its `messages`, `contents` or `input`.
    ///
    /// # Errors
    ///
    /// A mismatch when the body holds none.
    fn conversation(&self, sent: &Value) -> Result<Vec<Value>, AiMismatch>;
    /// The model's turn: the items `answered`, the response root, holds verbatim when its body is
    /// whole, else rebuilt from its stream's `messages`. `answer` is what the format read, each
    /// call with an id ([`with_ids`]), which fills the ids the provider left out.
    ///
    /// # Errors
    ///
    /// A mismatch when the root holds no turn this format answers with.
    fn assistant(&self, answered: &Value, answer: &AiAnswer) -> Result<Vec<Value>, AiMismatch>;
    /// The items that answer the model: its tools' results, or a user's next line.
    fn reply(&self, reply: &TurnReply<'_>) -> Vec<Value>;
    /// `sent` with `conversation` in place of its own.
    fn with_conversation(&self, sent: &Value, conversation: Vec<Value>) -> Value;
    /// The last user text `sent` holds, which opens a transcript.
    fn opening(&self, sent: &Value) -> Option<String>;
    /// The rows a judge reads of `conversation`, a list in this format's shape (D1475):
    /// what the user and the model said, the model's calls and the tools' results.
    fn lines(&self, conversation: &[Value]) -> Vec<Line>;
}

/// What answers the model's turn.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum TurnReply<'a> {
    /// The results of the tools it called, in call order.
    Tools(&'a [ToolReply]),
    /// A user's next line (E8b).
    User(&'a str),
}

/// One tool's result, for the call it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ToolReply {
    /// The id of the call it answers.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// The result; a string goes as it is, any other value as compact JSON.
    pub content: Value,
    /// Why there is no result; the model gets `{"error": …}`.
    pub error: Option<String>,
}

impl ToolReply {
    /// The result `content` for the call `id` of `name`.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, content: Value) -> Self {
        Self { id: id.into(), name: name.into(), content, error: None }
    }

    /// An error result for the call `id` of `name`.
    #[must_use]
    pub fn failed(id: impl Into<String>, name: impl Into<String>, error: impl Into<String>) -> Self {
        Self { id: id.into(), name: name.into(), content: Value::Null, error: Some(error.into()) }
    }

    /// The result as text: a string as it is, any other value as compact JSON, an error as
    /// `{"error": …}`.
    #[must_use]
    pub fn text(&self) -> String {
        match (&self.error, &self.content) {
            (Some(error), _) => json!({"error": error}).to_string(),
            (None, Value::String(text)) => text.clone(),
            (None, other) => other.to_string(),
        }
    }
}

/// The body that carries the conversation on: `sent`'s conversation, the model's turn and
/// `reply`.
///
/// # Errors
///
/// The format's mismatch.
pub fn next_body(
    turns: &dyn AiTurns,
    (sent, answered, answer): (&Value, &Value, &AiAnswer),
    reply: &TurnReply<'_>,
) -> Result<Value, AiMismatch> {
    let mut conversation = turns.conversation(sent)?;
    conversation.extend(turns.assistant(answered, answer)?);
    conversation.extend(turns.reply(reply));
    Ok(turns.with_conversation(sent, conversation))
}

/// `response.ai.messages`: `sent`'s conversation and the model's turn (D1353).
///
/// # Errors
///
/// The format's mismatch.
pub fn history(
    turns: &dyn AiTurns,
    (sent, answered, answer): (&Value, &Value, &AiAnswer),
) -> Result<Value, AiMismatch> {
    let mut conversation = turns.conversation(sent)?;
    conversation.extend(turns.assistant(answered, answer)?);
    Ok(Value::Array(conversation))
}

/// `answer` with an id on every call: one the provider left out becomes `vc_<turn>_<n>`, `n`
/// counting the turn's calls from 1 (D1351).
#[must_use]
pub fn with_ids(mut answer: AiAnswer, turn: usize) -> AiAnswer {
    for (at, call) in answer.tool_calls.iter_mut().enumerate() {
        call.id = call.id.take().or_else(|| Some(format!("vc_{turn}_{}", at.saturating_add(1))));
    }
    answer
}

/// The call ids of `answer`, in order, for the verbatim items that lack one.
fn ids(answer: &AiAnswer) -> impl Iterator<Item = String> + '_ {
    answer.tool_calls.iter().map(|call| call.id.clone().unwrap_or_default())
}

/// Sets `key` on each of `calls`, in order, to its call's id in `answer` when it lacks one.
fn fill_ids<'v>(calls: impl Iterator<Item = &'v mut Value>, key: &str, answer: &AiAnswer) {
    for (call, id) in calls.zip(ids(answer)) {
        if let Some(object) = call.as_object_mut().filter(|object| !object.get(key).is_some_and(Value::is_string)) {
            drop(object.insert(key.to_owned(), Value::String(id)));
        }
    }
}

/// The items of a format that answers each tool with an item of its own, made by `item`, and a
/// user with `{role: user, content}`.
fn one_each(reply: &TurnReply<'_>, item: fn(&ToolReply) -> Value) -> Vec<Value> {
    match reply {
        TurnReply::Tools(results) => results.iter().map(item).collect(),
        TurnReply::User(text) => vec![json!({"role": "user", "content": text})],
    }
}

/// The list at `key` of `sent`, or a mismatch at `body.<key>`.
fn list(sent: &Value, key: &str) -> Result<Vec<Value>, AiMismatch> {
    sent.get(key).and_then(Value::as_array).cloned().ok_or_else(|| AiMismatch::new(format!("body.{key}"), "a list"))
}

/// `sent` with `conversation` at `key`.
fn put(sent: &Value, key: &str, conversation: Vec<Value>) -> Value {
    let mut body = sent.clone();
    if let Some(object) = body.as_object_mut() {
        drop(object.insert(key.to_owned(), Value::Array(conversation)));
    }
    body
}

/// The text of a message's content: itself when a string, else its parts' `text`, joined.
fn text_of(content: &Value) -> Option<String> {
    match content {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => {
            let texts: Vec<&str> = parts.iter().filter_map(|part| part["text"].as_str()).collect();
            (!texts.is_empty()).then(|| texts.concat())
        }
        _ => None,
    }
}

/// The text of the last item of `items` whose `role` is `user` and that has some, read by `text`.
fn last_user(items: &[Value], text: fn(&Value) -> Option<String>) -> Option<String> {
    items.iter().rev().filter(|item| item["role"] == "user").find_map(text)
}

#[cfg(test)]
#[path = "turns_tests.rs"]
mod tests;
