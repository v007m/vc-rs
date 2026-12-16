//! `anthropic`: the Messages api (D1173).

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::normalise::{self, Pieces, StreamRead};
use super::{AiAnswer, AiFormat, AiMark, AiMismatch, AiStreamed, AiToolCall, AiUsage};

/// How one stream event is read.
type Handler = fn(&mut Read, &Value) -> Result<AiMark, AiMismatch>;

/// How one block delta is read.
type Delta = fn(&mut Read, &Value) -> AiMark;

/// Each stream event that carries something, by its `type`; any other (`ping`,
/// `content_block_stop`, `message_stop`) carries nothing.
const EVENTS: [(&str, Handler); 5] = [
    ("message_start", |read, data| Ok(read.start(data))),
    ("content_block_start", Read::block_start),
    ("content_block_delta", Read::block_delta),
    ("message_delta", |read, data| Ok(read.message_delta(data))),
    ("error", Read::error),
];

/// Each block delta that carries a token, by its `type`; any other (`signature_delta`) carries
/// nothing.
const DELTAS: [(&str, Delta); 3] = [
    ("text_delta", Read::text),
    ("thinking_delta", |_, _| AiMark::Reasoning),
    ("input_json_delta", |_, _| AiMark::Answer),
];

/// Reads the content blocks: `text` and `tool_use`, with `thinking` left out.
#[derive(Debug)]
pub struct Anthropic;

impl AiFormat for Anthropic {
    fn name(&self) -> &'static str {
        AiFormatName::Anthropic.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        if body["type"] == "error" {
            return Err(AiMismatch::reported("body.error", &body["error"]));
        }
        let content = body["content"].as_array().ok_or_else(|| AiMismatch::new("body.content", "content blocks"))?;
        let mut answer = AiAnswer {
            finish_reason: normalise::finish(&body["stop_reason"]),
            usage: Counts::default().overlay(&body["usage"]).usage(),
            model: normalise::text(body, "model"),
            ..AiAnswer::default()
        };
        for (at, block) in content.iter().enumerate() {
            read_block(&mut answer, at, block)?;
        }
        Ok(answer)
    }

    fn stream(&self, messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        normalise::streamed::<Read>(messages)
    }
}

fn read_block(answer: &mut AiAnswer, at: usize, block: &Value) -> Result<(), AiMismatch> {
    match block["type"].as_str() {
        Some("text") => answer.text.push_str(block["text"].as_str().unwrap_or_default()),
        Some("tool_use") => {
            let name = block["name"].as_str();
            let name = name.ok_or_else(|| AiMismatch::new(format!("body.content[{at}].name"), "a tool's name"))?;
            let args = normalise::args(&block["input"]);
            answer.tool_calls.push(AiToolCall { id: normalise::text(block, "id"), name: name.to_owned(), args });
        }
        _ => {}
    }
    Ok(())
}

/// The usage as Anthropic counts it: `input_tokens` leaves out the cache reads and writes.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    input: Option<u64>,
    cache_read: Option<u64>,
    cache_write: Option<u64>,
    output: Option<u64>,
}

impl Counts {
    /// These counts with the ones `usage` holds in their place: `message_delta` sends the
    /// output so far, and may send the input again.
    fn overlay(self, usage: &Value) -> Self {
        Self {
            input: normalise::count(usage, "/input_tokens").or(self.input),
            cache_read: normalise::count(usage, "/cache_read_input_tokens").or(self.cache_read),
            cache_write: normalise::count(usage, "/cache_creation_input_tokens").or(self.cache_write),
            output: normalise::count(usage, "/output_tokens").or(self.output),
        }
    }

    fn usage(self) -> AiUsage {
        AiUsage {
            input_tokens: normalise::sum(&[self.input, self.cache_read, self.cache_write]),
            output_tokens: self.output,
            cached_tokens: self.cache_read,
            cache_write_tokens: self.cache_write,
            reasoning_tokens: None,
        }
    }
}

/// The answer so far, an event at a time.
#[derive(Debug, Default)]
struct Read {
    at: usize,
    started: bool,
    text: String,
    calls: BTreeMap<u64, Pieces>,
    finish: Option<String>,
    counts: Counts,
    model: Option<String>,
}

impl Read {
    /// `message_start`: the model, and the input counts.
    fn start(&mut self, data: &Value) -> AiMark {
        self.started = true;
        let message = &data["message"];
        self.model = normalise::text(message, "model");
        self.counts = self.counts.overlay(&message["usage"]);
        AiMark::Nothing
    }

    /// A `tool_use` block opens a call with its id and name.
    fn block_start(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        let block = &data["content_block"];
        if block["type"] != "tool_use" {
            return Ok(AiMark::Nothing);
        }
        let index = self.index(data)?;
        self.calls.entry(index).or_default().add((&block["id"], &block["name"]), &Value::Null);
        Ok(AiMark::Answer)
    }

    /// A delta, read by its `type`; an `input_json_delta`'s piece joins its block's call.
    fn block_delta(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        let delta = &data["delta"];
        let kind = delta["type"].as_str().unwrap_or_default();
        let mark = DELTAS.iter().find(|(name, _)| *name == kind).map_or(AiMark::Nothing, |(_, read)| read(self, delta));
        if let Some(piece) = delta.get("partial_json") {
            let index = self.index(data)?;
            self.calls.entry(index).or_default().add((&Value::Null, &Value::Null), piece);
        }
        Ok(mark)
    }

    fn text(&mut self, delta: &Value) -> AiMark {
        self.text.push_str(delta["text"].as_str().unwrap_or_default());
        AiMark::Answer
    }

    /// `message_delta`: the stop reason and the output so far.
    fn message_delta(&mut self, data: &Value) -> AiMark {
        self.finish = normalise::finish(&data["delta"]["stop_reason"]).or_else(|| self.finish.take());
        self.counts = self.counts.overlay(&data["usage"]);
        AiMark::Nothing
    }

    fn error(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        Err(AiMismatch::reported(format!("messages[{}].data.error", self.at), &data["error"]))
    }

    fn index(&self, data: &Value) -> Result<u64, AiMismatch> {
        data["index"]
            .as_u64()
            .ok_or_else(|| AiMismatch::new(format!("messages[{}].data.index", self.at), "a block index"))
    }
}

impl StreamRead for Read {
    /// Takes in event `at`, by its data's `type`.
    fn message(&mut self, at: usize, message: &Map<String, Value>) -> Result<AiMark, AiMismatch> {
        let Some(data) = normalise::data(message) else { return Ok(AiMark::Nothing) };
        self.at = at;
        let kind = data["type"].as_str().unwrap_or_default();
        EVENTS.iter().find(|(name, _)| *name == kind).map_or(Ok(AiMark::Nothing), |(_, read)| read(self, data))
    }

    fn answer(self) -> Result<AiAnswer, AiMismatch> {
        if !self.started {
            return Err(AiMismatch::new("messages", "a `message_start` event"));
        }
        Ok(AiAnswer {
            text: self.text,
            tool_calls: normalise::calls(self.calls, "messages[*].data.content_block.name")?,
            contexts: Vec::new(),
            finish_reason: self.finish,
            usage: self.counts.usage(),
            model: self.model,
        })
    }
}

#[cfg(test)]
#[path = "anthropic_tests.rs"]
mod tests;
