//! `gemini`: the conversation is `contents`; the model's turn is its content, thought
//! signatures kept, and the tool results one user content of `functionResponse` parts, each an
//! object (D1351).

use serde_json::{Value, json};

use super::{AiTurns, ToolReply, TurnReply, fill_ids, last_user, list, put};
use crate::ai::{AiAnswer, AiMismatch};

/// The key that holds the conversation.
const KEY: &str = "contents";

/// Gemini's conversation.
#[derive(Debug)]
pub struct GeminiTurns;

impl AiTurns for GeminiTurns {
    fn conversation(&self, sent: &Value) -> Result<Vec<Value>, AiMismatch> {
        list(sent, KEY)
    }

    /// `candidates[0].content`'s parts verbatim, or every chunk's, in order; an empty text part a
    /// stream ends with is left out, since Gemini refuses one.
    fn assistant(&self, answered: &Value, answer: &AiAnswer) -> Result<Vec<Value>, AiMismatch> {
        let streamed = answered.get("messages").and_then(Value::as_array);
        let chunks: Vec<&Value> = streamed.map_or_else(
            || answered.get("body").into_iter().collect(),
            |messages| messages.iter().filter_map(|message| message.get("data")).collect(),
        );
        let parts = chunks.iter().filter_map(|chunk| chunk.pointer("/candidates/0/content/parts")?.as_array());
        let mut parts: Vec<Value> = parts.flatten().filter(|part| **part != json!({"text": ""})).cloned().collect();
        if parts.is_empty() {
            return Err(AiMismatch::new("body.candidates[0].content.parts", "the model's parts"));
        }
        fill_ids(parts.iter_mut().filter_map(|part| part.get_mut("functionCall")), "id", answer);
        Ok(vec![json!({"role": "model", "parts": parts})])
    }

    fn reply(&self, reply: &TurnReply<'_>) -> Vec<Value> {
        match reply {
            TurnReply::Tools(results) => {
                vec![json!({"role": "user", "parts": results.iter().map(part).collect::<Vec<_>>()})]
            }
            TurnReply::User(text) => vec![json!({"role": "user", "parts": [{"text": text}]})],
        }
    }

    fn with_conversation(&self, sent: &Value, conversation: Vec<Value>) -> Value {
        put(sent, KEY, conversation)
    }

    fn opening(&self, sent: &Value) -> Option<String> {
        last_user(sent.get(KEY)?.as_array()?, |content| {
            let texts: Vec<&str> =
                content["parts"].as_array()?.iter().filter_map(|part| part["text"].as_str()).collect();
            (!texts.is_empty()).then(|| texts.concat())
        })
    }
}

/// A result's part: an object as it is, any other value under `result`, an error under `error`.
fn part(result: &ToolReply) -> Value {
    let response = match (&result.error, &result.content) {
        (Some(error), _) => json!({"error": error}),
        (None, Value::Object(object)) => Value::Object(object.clone()),
        (None, other) => json!({"result": other}),
    };
    json!({"functionResponse": {"name": result.name, "id": result.id, "response": response}})
}

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
