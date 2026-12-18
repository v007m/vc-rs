//! `openai-chat`: the Chat Completions api, and the many servers that copy it (D1173).

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::normalise::{self, Pieces, StreamRead};
use super::turns;
use super::{AiAnswer, AiFormat, AiMark, AiMismatch, AiStreamed, AiToolCall, AiTurns, AiUsage, logprobs};

/// Where servers stream reasoning: `reasoning_content`, or `reasoning` as some local servers send it.
const REASONING: [&str; 2] = ["reasoning_content", "reasoning"];

/// Reads `choices[0]`: its message whole, or its deltas streamed.
#[derive(Debug)]
pub struct OpenaiChat;

impl AiFormat for OpenaiChat {
    fn name(&self) -> &'static str {
        AiFormatName::OpenaiChat.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        if let Some(error) = body.get("error") {
            return Err(AiMismatch::reported("body.error", error));
        }
        let message = body
            .pointer("/choices/0/message")
            .filter(|message| message.is_object())
            .ok_or_else(|| AiMismatch::new("body.choices[0].message", "a message"))?;
        let calls = message["tool_calls"].as_array().map_or_else(|| Ok(Vec::new()), |calls| whole_calls(calls))?;
        Ok(AiAnswer {
            text: content(&message["content"]),
            tool_calls: calls,
            contexts: Vec::new(),
            vectors: Vec::new(),
            logprobs: body.pointer("/choices/0/logprobs/content").and_then(logprobs::openai),
            finish_reason: normalise::finish(&body["choices"][0]["finish_reason"]),
            usage: usage(&body["usage"]),
            model: normalise::text(body, "model"),
        })
    }

    fn stream(&self, messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        normalise::streamed::<Read>(messages)
    }

    fn turns(&self) -> Option<&dyn AiTurns> {
        Some(&turns::OpenaiChatTurns)
    }
}

/// A message's content: its text, or its parts' texts joined.
fn content(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|part| part["text"].as_str()).collect(),
        _ => String::new(),
    }
}

fn whole_calls(calls: &[Value]) -> Result<Vec<AiToolCall>, AiMismatch> {
    let call = |(at, call): (usize, &Value)| {
        let name = call.pointer("/function/name").and_then(Value::as_str);
        let path = || format!("body.choices[0].message.tool_calls[{at}].function.name");
        let name = name.ok_or_else(|| AiMismatch::new(path(), "a tool's name"))?;
        let args = normalise::args(&call["function"]["arguments"]);
        Ok(AiToolCall { id: normalise::text(call, "id"), name: name.to_owned(), args })
    };
    calls.iter().enumerate().map(call).collect()
}

/// `prompt_tokens` already counts the cached tokens, and `completion_tokens` the reasoning ones.
fn usage(usage: &Value) -> AiUsage {
    AiUsage {
        input_tokens: normalise::count(usage, "/prompt_tokens"),
        output_tokens: normalise::count(usage, "/completion_tokens"),
        cached_tokens: normalise::count(usage, "/prompt_tokens_details/cached_tokens"),
        cache_write_tokens: None,
        reasoning_tokens: normalise::count(usage, "/completion_tokens_details/reasoning_tokens"),
    }
}

/// The answer so far, a chunk at a time.
#[derive(Debug, Default)]
struct Read {
    text: String,
    calls: BTreeMap<u64, Pieces>,
    finish: Option<String>,
    usage: AiUsage,
    model: Option<String>,
    chose: bool,
}

impl Read {
    fn choice(&mut self, choice: &Value) -> AiMark {
        self.finish = normalise::finish(&choice["finish_reason"]).or_else(|| self.finish.take());
        let delta = &choice["delta"];
        let called = self.tool_parts(&delta["tool_calls"]);
        let reasons = || REASONING.iter().any(|key| delta[*key].as_str().is_some_and(|text| !text.is_empty()));
        match delta["content"].as_str().filter(|text| !text.is_empty()) {
            Some(text) => {
                self.text.push_str(text);
                AiMark::Answer
            }
            None if called => AiMark::Answer,
            None if reasons() => AiMark::Reasoning,
            None => AiMark::Nothing,
        }
    }

    /// Adds each part to its call by `index`: the first part carries the id and the name, the
    /// rest the arguments a piece at a time.
    fn tool_parts(&mut self, parts: &Value) -> bool {
        let Some(parts) = parts.as_array() else { return false };
        for (at, part) in parts.iter().enumerate() {
            let index = part["index"].as_u64().or_else(|| u64::try_from(at).ok()).unwrap_or_default();
            let function = &part["function"];
            self.calls.entry(index).or_default().add((&part["id"], &function["name"]), &function["arguments"]);
        }
        !parts.is_empty()
    }
}

impl StreamRead for Read {
    /// Takes in chunk `at`. The usage comes in a last chunk with no choices.
    fn message(&mut self, at: usize, message: &Map<String, Value>) -> Result<AiMark, AiMismatch> {
        let Some(data) = normalise::data(message) else { return Ok(AiMark::Nothing) };
        if let Some(error) = data.get("error") {
            return Err(AiMismatch::reported(format!("messages[{at}].data.error"), error));
        }
        self.model = normalise::text(data, "model").or_else(|| self.model.take());
        if data["usage"].is_object() {
            self.usage = usage(&data["usage"]);
        }
        let Some(choices) = data.get("choices") else { return Ok(AiMark::Nothing) };
        let choices =
            choices.as_array().ok_or_else(|| AiMismatch::new(format!("messages[{at}].data.choices"), "an array"))?;
        self.chose = true;
        Ok(choices.first().map_or(AiMark::Nothing, |choice| self.choice(choice)))
    }

    fn answer(self) -> Result<AiAnswer, AiMismatch> {
        if !self.chose {
            return Err(AiMismatch::new("messages", "a chunk with `choices`"));
        }
        Ok(AiAnswer {
            text: self.text,
            tool_calls: normalise::calls(self.calls, "messages[*].data.choices[0].delta.tool_calls")?,
            contexts: Vec::new(),
            vectors: Vec::new(),
            logprobs: None,
            finish_reason: self.finish,
            usage: self.usage,
            model: self.model,
        })
    }
}

#[cfg(test)]
#[path = "openai_chat_tests.rs"]
mod tests;
