//! `openai-responses`: the conversation is `input`; the model's turn is every item of its
//! `output`, reasoning included, as the provider asks of reasoning models, and each tool result a
//! `function_call_output` item (D1351).

use serde_json::{Value, json};

use super::lines::{Line, Names, answered, called, said};
use super::{AiTurns, TurnReply, fill_ids, last_user, one_each, put, text_of};
use crate::ai::{AiAnswer, AiMismatch};

/// The key that holds the conversation.
const KEY: &str = "input";

/// The events that end a stream with the whole response.
const ENDS: [&str; 2] = ["response.completed", "response.incomplete"];

/// The Responses api's conversation.
#[derive(Debug)]
pub struct OpenaiResponsesTurns;

impl AiTurns for OpenaiResponsesTurns {
    /// `input` as a list; a text `input` is one user message.
    fn conversation(&self, sent: &Value) -> Result<Vec<Value>, AiMismatch> {
        match sent.get(KEY) {
            Some(Value::Array(items)) => Ok(items.clone()),
            Some(Value::String(text)) => Ok(vec![json!({"role": "user", "content": text})]),
            _ => Err(AiMismatch::new("body.input", "a text or a list of items")),
        }
    }

    /// `body.output` verbatim, or the `output` of the event that ended the stream.
    fn assistant(&self, answered: &Value, answer: &AiAnswer) -> Result<Vec<Value>, AiMismatch> {
        let output = match answered.get("messages").and_then(Value::as_array) {
            Some(messages) => {
                ended(messages).ok_or_else(|| AiMismatch::new("messages", "a `response.completed` event"))?
            }
            None => answered.pointer("/body/output").ok_or_else(|| AiMismatch::new("body.output", "output items"))?,
        };
        let mut items = output.as_array().cloned().ok_or_else(|| AiMismatch::new("body.output", "output items"))?;
        fill_ids(items.iter_mut().filter(|item| item["type"] == "function_call"), "call_id", answer);
        Ok(items)
    }

    fn reply(&self, reply: &TurnReply<'_>) -> Vec<Value> {
        one_each(reply, |result| json!({"type": "function_call_output", "call_id": result.id, "output": result.text()}))
    }

    fn with_conversation(&self, sent: &Value, conversation: Vec<Value>) -> Value {
        put(sent, KEY, conversation)
    }

    fn opening(&self, sent: &Value) -> Option<String> {
        match sent.get(KEY)? {
            Value::String(text) => Some(text.clone()),
            Value::Array(items) => last_user(items, |item| text_of(&item["content"])),
            _ => None,
        }
    }

    /// Each item: a message, a `function_call` or a `function_call_output`.
    fn lines(&self, conversation: &[Value]) -> Vec<Line> {
        let mut names = Names::default();
        conversation.iter().filter_map(|item| item_line(item, &mut names)).collect()
    }
}

/// An item's row; `None` for one that is neither said nor a call nor a result, such as reasoning.
fn item_line(item: &Value, names: &mut Names) -> Option<Line> {
    match item["type"].as_str() {
        Some("function_call") => {
            let name = item["name"].as_str().unwrap_or_default();
            names.add(&item["call_id"], name);
            Some(called(name, &item["arguments"]))
        }
        Some("function_call_output") => Some(answered(names.of(&item["call_id"]), &item["output"])),
        _ => said(item["role"].as_str()?, &text_of(&item["content"])?),
    }
}

/// The `response.output` of the last event in `messages` that ended the stream.
fn ended(messages: &[Value]) -> Option<&Value> {
    let ends = messages.iter().rev().filter_map(|message| message.get("data"));
    ends.filter(|data| data["type"].as_str().is_some_and(|kind| ENDS.contains(&kind)))
        .find_map(|data| data.pointer("/response/output"))
}

#[cfg(test)]
#[path = "openai_responses_tests.rs"]
mod tests;
