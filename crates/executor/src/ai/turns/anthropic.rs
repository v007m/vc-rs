//! `anthropic`: the conversation is `messages`; the model's turn is its content blocks, thinking
//! and its signatures kept, and the tool results one user message of `tool_result` blocks (D1351).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::lines::{Line, Names, answered, called, said};
use super::{AiTurns, TurnReply, fill_ids, last_user, list, put, text_of};
use crate::ai::normalise;
use crate::ai::{AiAnswer, AiMismatch};

/// The key that holds the conversation.
const KEY: &str = "messages";

/// Where a delta's piece goes: its type, the key it is at, and the block's key it is added to.
/// `input_json_delta`'s pieces make the `input` text, parsed when the stream ends.
const PIECES: [(&str, &str, &str); 4] = [
    ("text_delta", "text", "text"),
    ("thinking_delta", "thinking", "thinking"),
    ("signature_delta", "signature", "signature"),
    ("input_json_delta", "partial_json", INPUT),
];

/// A block being rebuilt, and its `input` text so far.
type Building = (Map<String, Value>, String);

/// The block key whose pieces are JSON text.
const INPUT: &str = "input";

/// The Messages api's conversation.
#[derive(Debug)]
pub struct AnthropicTurns;

impl AiTurns for AnthropicTurns {
    fn conversation(&self, sent: &Value) -> Result<Vec<Value>, AiMismatch> {
        list(sent, KEY)
    }

    /// `body.content` verbatim, or the blocks rebuilt from the stream's events.
    fn assistant(&self, answered: &Value, answer: &AiAnswer) -> Result<Vec<Value>, AiMismatch> {
        let whole = || answered.pointer("/body/content").and_then(Value::as_array).cloned();
        let blocks =
            answered.get("messages").and_then(Value::as_array).map_or_else(whole, |messages| streamed(messages));
        let mut blocks = blocks.ok_or_else(|| AiMismatch::new("body.content", "content blocks"))?;
        fill_ids(blocks.iter_mut().filter(|block| block["type"] == "tool_use"), "id", answer);
        Ok(vec![json!({"role": "assistant", "content": blocks})])
    }

    fn reply(&self, reply: &TurnReply<'_>) -> Vec<Value> {
        let content = match reply {
            TurnReply::Tools(results) => results.iter().map(|result| {
                let mut block = json!({"type": "tool_result", "tool_use_id": result.id, "content": result.text()});
                if result.error.is_some() {
                    block["is_error"] = Value::Bool(true);
                }
                block
            }),
            TurnReply::User(text) => return vec![json!({"role": "user", "content": text})],
        };
        vec![json!({"role": "user", "content": content.collect::<Vec<_>>()})]
    }

    fn with_conversation(&self, sent: &Value, conversation: Vec<Value>) -> Value {
        put(sent, KEY, conversation)
    }

    fn opening(&self, sent: &Value) -> Option<String> {
        last_user(sent.get(KEY)?.as_array()?, |message| text_of(&message["content"]))
    }

    /// Each message's text, or its blocks: `text`, `tool_use` and `tool_result`.
    fn lines(&self, conversation: &[Value]) -> Vec<Line> {
        let mut names = Names::default();
        let mut lines = Vec::new();
        for message in conversation {
            let role = message["role"].as_str().unwrap_or_default();
            match &message["content"] {
                Value::Array(blocks) => {
                    lines.extend(blocks.iter().filter_map(|block| block_line(role, block, &mut names)));
                }
                content => lines.extend(text_of(content).and_then(|text| said(role, &text))),
            }
        }
        lines
    }
}

/// How a block of each type reads as a row, given the message's role and the calls so far.
type BlockRow = fn(&str, &Value, &mut Names) -> Option<Line>;

/// The block types that make rows; any other, such as thinking, is left out.
const BLOCK_ROWS: [(&str, BlockRow); 3] = [("text", text_row), ("tool_use", call_row), ("tool_result", result_row)];

/// A content block's row: what `role` said, a call, or a tool's result; `None` for any other
/// block, such as thinking.
fn block_line(role: &str, block: &Value, names: &mut Names) -> Option<Line> {
    let kind = block["type"].as_str()?;
    let (_, row) = BLOCK_ROWS.iter().find(|(word, _)| *word == kind)?;
    row(role, block, names)
}

fn text_row(role: &str, block: &Value, _: &mut Names) -> Option<Line> {
    said(role, block["text"].as_str()?)
}

fn call_row(_: &str, block: &Value, names: &mut Names) -> Option<Line> {
    let name = block["name"].as_str()?;
    names.add(&block["id"], name);
    Some(called(name, &block["input"]))
}

fn result_row(_: &str, block: &Value, names: &mut Names) -> Option<Line> {
    let content = block.get("content")?;
    let content = text_of(content).map_or_else(|| content.clone(), Value::String);
    Some(answered(names.of(&block["tool_use_id"]), &content))
}

/// The blocks a stream's events made, in index order; `None` when no block started.
fn streamed(messages: &[Value]) -> Option<Vec<Value>> {
    let mut blocks: BTreeMap<u64, Building> = BTreeMap::new();
    for data in messages.iter().filter_map(|message| message.get("data")) {
        let Some(index) = data["index"].as_u64() else { continue };
        match data["type"].as_str() {
            Some("content_block_start") => {
                let block = data["content_block"].as_object().cloned().unwrap_or_default();
                drop(blocks.insert(index, (block, String::new())));
            }
            Some("content_block_delta") => {
                if let Some((block, input)) = blocks.get_mut(&index) {
                    add(block, input, &data["delta"]);
                }
            }
            _ => {}
        }
    }
    (!blocks.is_empty()).then(|| blocks.into_values().map(finish).collect())
}

/// Adds `delta`'s piece to its block, or to the block's `input` text.
fn add(block: &mut Map<String, Value>, input: &mut String, delta: &Value) {
    let kind = delta["type"].as_str().unwrap_or_default();
    let Some((_, from, to)) = PIECES.iter().find(|(name, _, _)| *name == kind) else { return };
    let piece = delta[*from].as_str().unwrap_or_default();
    if *to == INPUT {
        input.push_str(piece);
        return;
    }
    let mut text = block.get(*to).and_then(Value::as_str).unwrap_or_default().to_owned();
    text.push_str(piece);
    drop(block.insert((*to).to_owned(), Value::String(text)));
}

/// A rebuilt block; a `tool_use` block's input is its pieces parsed.
fn finish((mut block, input): Building) -> Value {
    if block.get("type").is_some_and(|kind| kind == "tool_use") {
        drop(block.insert(INPUT.to_owned(), normalise::args(&Value::String(input))));
    }
    Value::Object(block)
}

#[cfg(test)]
#[path = "anthropic_tests.rs"]
mod tests;
