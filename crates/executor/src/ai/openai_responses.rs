//! `openai-responses`: the Responses api (D1173).

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::normalise::{self, Pieces, StreamRead};
use super::turns;
use super::{AiAnswer, AiFormat, AiMark, AiMismatch, AiStreamed, AiToolCall, AiTurns, AiUsage, TokenLogprob, logprobs};

/// How one stream event is read.
type Handler = normalise::Handler<Read>;

/// Each stream event that carries something, by its `type`; any other (`response.in_progress`,
/// `response.content_part.added`, the `.done` events) carries nothing.
const EVENTS: [(&str, Handler); 10] = [
    ("response.created", |read, data| Ok(read.created(data))),
    ("response.output_text.delta", |read, data| Ok(read.text(data))),
    ("response.reasoning_summary_text.delta", |_, _| Ok(AiMark::Reasoning)),
    ("response.reasoning_text.delta", |_, _| Ok(AiMark::Reasoning)),
    ("response.output_item.added", Read::item),
    ("response.function_call_arguments.delta", Read::arguments),
    ("response.completed", Read::ended),
    ("response.incomplete", Read::ended),
    ("response.failed", Read::ended),
    ("error", Read::error),
];

/// Reads the `output` items: `message` text and `function_call`s, with `reasoning` left out.
#[derive(Debug)]
pub struct OpenaiResponses;

impl AiFormat for OpenaiResponses {
    fn name(&self) -> &'static str {
        AiFormatName::OpenaiResponses.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        if body["error"].is_object() {
            return Err(AiMismatch::reported("body.error", &body["error"]));
        }
        let output = body["output"].as_array().ok_or_else(|| AiMismatch::new("body.output", "output items"))?;
        let mut answer =
            AiAnswer { usage: usage(&body["usage"]), model: normalise::text(body, "model"), ..AiAnswer::default() };
        for (at, item) in output.iter().enumerate() {
            read_item(&mut answer, at, item)?;
        }
        answer.finish_reason = finish(body, !answer.tool_calls.is_empty());
        answer.logprobs = output_logprobs(output);
        Ok(answer)
    }

    fn stream(&self, messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        normalise::streamed::<Read>(messages)
    }

    fn turns(&self) -> Option<&dyn AiTurns> {
        Some(&turns::OpenaiResponsesTurns)
    }
}

fn read_item(answer: &mut AiAnswer, at: usize, item: &Value) -> Result<(), AiMismatch> {
    match item["type"].as_str() {
        Some("message") => answer.text.push_str(&message_text(&item["content"])),
        Some("function_call") => {
            let name = item["name"].as_str();
            let name = name.ok_or_else(|| AiMismatch::new(format!("body.output[{at}].name"), "a tool's name"))?;
            let args = normalise::args(&item["arguments"]);
            answer.tool_calls.push(AiToolCall { id: normalise::text(item, "call_id"), name: name.to_owned(), args });
        }
        _ => {}
    }
    Ok(())
}

/// The `logprobs` of every message's `output_text` parts, in order; `None` when no part has any.
fn output_logprobs(output: &[Value]) -> Option<Vec<TokenLogprob>> {
    let messages = output.iter().filter(|item| item["type"] == "message");
    let parts = messages.filter_map(|item| item["content"].as_array()).flatten();
    let texts = parts.filter(|part| part["type"] == "output_text");
    let lists: Vec<Vec<TokenLogprob>> = texts.filter_map(|part| logprobs::openai(&part["logprobs"])).collect();
    (!lists.is_empty()).then(|| lists.concat())
}

/// A message's `output_text` parts joined; a refusal is not answer text.
fn message_text(content: &Value) -> String {
    let parts = content.as_array().map_or(&[][..], Vec::as_slice);
    parts.iter().filter(|part| part["type"] == "output_text").filter_map(|part| part["text"].as_str()).collect()
}

/// Why `response` stopped: `incomplete_details.reason` when it stopped early, else `tool_calls`
/// when it called a tool and `stop` when it completed; any other status as sent.
fn finish(response: &Value, called: bool) -> Option<String> {
    let completed =
        || (response["status"] == "completed").then(|| if called { "tool_calls" } else { "stop" }.to_owned());
    normalise::finish(&response["incomplete_details"]["reason"])
        .or_else(completed)
        .or_else(|| normalise::text(response, "status"))
}

/// `input_tokens` already counts the cached tokens, and `output_tokens` the reasoning ones.
fn usage(usage: &Value) -> AiUsage {
    AiUsage {
        input_tokens: normalise::count(usage, "/input_tokens"),
        output_tokens: normalise::count(usage, "/output_tokens"),
        cached_tokens: normalise::count(usage, "/input_tokens_details/cached_tokens"),
        cache_write_tokens: None,
        reasoning_tokens: normalise::count(usage, "/output_tokens_details/reasoning_tokens"),
    }
}

/// The answer so far, an event at a time.
#[derive(Debug, Default)]
struct Read {
    at: usize,
    started: bool,
    text: String,
    calls: BTreeMap<u64, Pieces>,
    /// The response as `response.created` and then the event that ended it sent it.
    response: Value,
    ended: bool,
}

impl StreamRead for Read {
    /// Takes in event `at`, by its data's `type`.
    fn message(&mut self, at: usize, message: &Map<String, Value>) -> Result<AiMark, AiMismatch> {
        self.at = at;
        normalise::typed(self, message, &EVENTS)
    }

    /// A stream cut off before its last event has no finish and no usage.
    fn answer(self) -> Result<AiAnswer, AiMismatch> {
        if !self.started {
            return Err(AiMismatch::new("messages", "a `response.created` event"));
        }
        let tool_calls = normalise::calls(self.calls, "messages[*].data.item.name")?;
        let finish_reason = self.ended.then(|| finish(&self.response, !tool_calls.is_empty())).flatten();
        Ok(AiAnswer {
            text: self.text,
            tool_calls,
            contexts: Vec::new(),
            vectors: Vec::new(),
            logprobs: None,
            finish_reason,
            usage: usage(&self.response["usage"]),
            model: normalise::text(&self.response, "model"),
        })
    }
}

impl Read {
    fn created(&mut self, data: &Value) -> AiMark {
        self.started = true;
        self.response = data["response"].clone();
        AiMark::Nothing
    }

    fn text(&mut self, data: &Value) -> AiMark {
        self.text.push_str(data["delta"].as_str().unwrap_or_default());
        AiMark::Answer
    }

    /// A `function_call` item opens a call with its `call_id` and name.
    fn item(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        let item = &data["item"];
        if item["type"] != "function_call" {
            return Ok(AiMark::Nothing);
        }
        let index = normalise::index(data, (self.at, "output_index"))?;
        self.calls.entry(index).or_default().add((&item["call_id"], &item["name"]), &item["arguments"]);
        Ok(AiMark::Answer)
    }

    /// A piece of a call's arguments, joined to its item's call.
    fn arguments(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        let index = normalise::index(data, (self.at, "output_index"))?;
        self.calls.entry(index).or_default().add((&Value::Null, &Value::Null), &data["delta"]);
        Ok(AiMark::Answer)
    }

    fn error(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        Err(AiMismatch::reported(format!("messages[{}].data", self.at), data))
    }

    /// `response.completed`, `.incomplete` or `.failed`: the finish and the usage, or the error.
    fn ended(&mut self, data: &Value) -> Result<AiMark, AiMismatch> {
        let response = &data["response"];
        if response["error"].is_object() {
            return Err(AiMismatch::reported(format!("messages[{}].data.response.error", self.at), &response["error"]));
        }
        self.response = response.clone();
        self.ended = true;
        Ok(AiMark::Nothing)
    }
}

#[cfg(test)]
#[path = "openai_responses_tests.rs"]
mod tests;
