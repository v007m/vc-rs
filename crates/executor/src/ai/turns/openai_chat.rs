//! `openai-chat`: the conversation is `messages`; the model's turn is its message, and each tool
//! result a `tool` message (D1351).

use serde_json::{Map, Value, json};

use super::lines::{Line, Names, answered, called, said};
use super::{AiTurns, TurnReply, fill_ids, last_user, list, one_each, put, text_of};
use crate::ai::{AiAnswer, AiMismatch, AiToolCall};

/// The key that holds the conversation.
const KEY: &str = "messages";

/// Chat Completions' conversation.
#[derive(Debug)]
pub struct OpenaiChatTurns;

impl AiTurns for OpenaiChatTurns {
    fn conversation(&self, sent: &Value) -> Result<Vec<Value>, AiMismatch> {
        list(sent, KEY)
    }

    /// `choices[0].message`'s content and its calls verbatim when the body is whole, else the
    /// text and the calls the stream made.
    fn assistant(&self, answered: &Value, answer: &AiAnswer) -> Result<Vec<Value>, AiMismatch> {
        if answered.get("messages").is_some_and(Value::is_array) {
            return Ok(vec![streamed(answer)]);
        }
        let message = answered.pointer("/body/choices/0/message").and_then(Value::as_object);
        let message = message.ok_or_else(|| AiMismatch::new("body.choices[0].message", "a message"))?;
        let mut turn = Map::from_iter([
            ("role".to_owned(), json!("assistant")),
            ("content".to_owned(), message.get("content").cloned().unwrap_or(Value::Null)),
        ]);
        if let Some(calls) = message.get("tool_calls").and_then(Value::as_array).filter(|calls| !calls.is_empty()) {
            let mut calls = calls.clone();
            fill_ids(calls.iter_mut(), "id", answer);
            drop(turn.insert("tool_calls".to_owned(), Value::Array(calls)));
        }
        Ok(vec![Value::Object(turn)])
    }

    fn reply(&self, reply: &TurnReply<'_>) -> Vec<Value> {
        one_each(reply, |result| json!({"role": "tool", "tool_call_id": result.id, "content": result.text()}))
    }

    fn with_conversation(&self, sent: &Value, conversation: Vec<Value>) -> Value {
        put(sent, KEY, conversation)
    }

    fn opening(&self, sent: &Value) -> Option<String> {
        last_user(sent.get(KEY)?.as_array()?, |message| text_of(&message["content"]))
    }

    fn lines(&self, conversation: &[Value]) -> Vec<Line> {
        let mut names = Names::default();
        conversation.iter().flat_map(|message| message_lines(message, &mut names)).collect()
    }
}

/// A message's rows: a tool result, or its text and then its calls.
fn message_lines(message: &Value, names: &mut Names) -> Vec<Line> {
    let role = message["role"].as_str().unwrap_or_default();
    if role == "tool" {
        return vec![answered(names.of(&message["tool_call_id"]), &message["content"])];
    }
    let mut lines: Vec<Line> = text_of(&message["content"]).and_then(|text| said(role, &text)).into_iter().collect();
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        let name = call["function"]["name"].as_str().unwrap_or_default();
        names.add(&call["id"], name);
        lines.push(called(name, &call["function"]["arguments"]));
    }
    lines
}

/// The turn a stream made: its text, null beside calls when empty, and its calls.
fn streamed(answer: &AiAnswer) -> Value {
    if answer.tool_calls.is_empty() {
        return json!({"role": "assistant", "content": answer.text});
    }
    let content = if answer.text.is_empty() { Value::Null } else { Value::String(answer.text.clone()) };
    let calls: Vec<Value> = answer.tool_calls.iter().map(call).collect();
    json!({"role": "assistant", "content": content, "tool_calls": calls})
}

/// A call as the api writes it: its arguments as compact JSON, or the text the model sent.
fn call(call: &AiToolCall) -> Value {
    let arguments = match &call.args {
        Value::String(text) => text.clone(),
        args => args.to_string(),
    };
    json!({"id": call.id, "type": "function", "function": {"name": call.name, "arguments": arguments}})
}

#[cfg(test)]
#[path = "openai_chat_tests.rs"]
mod tests;
