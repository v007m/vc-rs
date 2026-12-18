//! `gemini`: Gemini's `generateContent`, and `streamGenerateContent?alt=sse`, whose every event is
//! a whole chunk of the same shape (D1173).

use serde_json::{Map, Value};
use vc_model::AiFormatName;

use super::normalise::{self, StreamRead};
use super::turns;
use super::{AiAnswer, AiFormat, AiMark, AiMismatch, AiStreamed, AiToolCall, AiTurns, AiUsage, TokenLogprob, logprobs};

/// Reads `candidates[0].content.parts`: text and `functionCall`s, with `thought` parts left out.
#[derive(Debug)]
pub struct Gemini;

impl AiFormat for Gemini {
    fn name(&self) -> &'static str {
        AiFormatName::Gemini.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        let mut read = Read::default();
        let _: AiMark = read.chunk("body", body)?;
        read.done().ok_or_else(|| AiMismatch::new("body.candidates", "candidates"))
    }

    fn stream(&self, messages: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        normalise::streamed::<Read>(messages)
    }

    fn turns(&self) -> Option<&dyn AiTurns> {
        Some(&turns::GeminiTurns)
    }
}

/// `promptTokenCount` already counts the cached tokens; `candidatesTokenCount` leaves out the
/// thinking, which is added.
fn usage(meta: &Value) -> AiUsage {
    let thoughts = normalise::count(meta, "/thoughtsTokenCount");
    AiUsage {
        input_tokens: normalise::count(meta, "/promptTokenCount"),
        output_tokens: normalise::sum(&[normalise::count(meta, "/candidatesTokenCount"), thoughts]),
        cached_tokens: normalise::count(meta, "/cachedContentTokenCount"),
        cache_write_tokens: None,
        reasoning_tokens: thoughts,
    }
}

/// The stronger of two marks: an answer over reasoning over nothing.
const fn stronger(one: AiMark, other: AiMark) -> AiMark {
    match (one, other) {
        (AiMark::Answer, _) | (_, AiMark::Answer) => AiMark::Answer,
        (AiMark::Reasoning, _) | (_, AiMark::Reasoning) => AiMark::Reasoning,
        _ => AiMark::Nothing,
    }
}

/// The answer so far, a chunk at a time; a whole body is one chunk.
#[derive(Debug, Default)]
struct Read {
    answered: bool,
    text: String,
    calls: Vec<AiToolCall>,
    finish: Option<String>,
    usage: AiUsage,
    model: Option<String>,
    logprobs: Option<Vec<TokenLogprob>>,
}

impl Read {
    /// Takes in the chunk at `path`. The last `usageMetadata` holds the counts; a prompt that
    /// was blocked answers nothing, filtered.
    fn chunk(&mut self, path: &str, chunk: &Value) -> Result<AiMark, AiMismatch> {
        if chunk["error"].is_object() {
            return Err(AiMismatch::reported(format!("{path}.error"), &chunk["error"]));
        }
        self.model = normalise::text(chunk, "modelVersion").or_else(|| self.model.take());
        if chunk["usageMetadata"].is_object() {
            self.usage = usage(&chunk["usageMetadata"]);
        }
        if chunk.pointer("/promptFeedback/blockReason").is_some() {
            self.answered = true;
            self.finish = Some("content_filter".to_owned());
        }
        let Some(candidates) = chunk.get("candidates") else { return Ok(AiMark::Nothing) };
        let candidates =
            candidates.as_array().ok_or_else(|| AiMismatch::new(format!("{path}.candidates"), "an array"))?;
        self.answered = true;
        candidates.first().map_or(Ok(AiMark::Nothing), |candidate| self.candidate(path, candidate))
    }

    fn candidate(&mut self, path: &str, candidate: &Value) -> Result<AiMark, AiMismatch> {
        self.finish = normalise::finish(&candidate["finishReason"]).or_else(|| self.finish.take());
        if let Some(found) = logprobs::gemini(&candidate["logprobsResult"]) {
            self.logprobs.get_or_insert_with(Vec::new).extend(found);
        }
        let parts = candidate.pointer("/content/parts").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let mut mark = AiMark::Nothing;
        for (at, part) in parts.iter().enumerate() {
            let place = || format!("{path}.candidates[0].content.parts[{at}].functionCall.name");
            mark = stronger(mark, self.part(part, place)?);
        }
        Ok(mark)
    }

    /// A `functionCall` part is a whole call; `place` names where its name should be.
    fn part(&mut self, part: &Value, place: impl Fn() -> String) -> Result<AiMark, AiMismatch> {
        if let Some(call) = part.get("functionCall") {
            let name = call["name"].as_str().ok_or_else(|| AiMismatch::new(place(), "a tool's name"))?;
            let args = normalise::args(&call["args"]);
            self.calls.push(AiToolCall { id: normalise::text(call, "id"), name: name.to_owned(), args });
            return Ok(AiMark::Answer);
        }
        let Some(text) = part["text"].as_str().filter(|text| !text.is_empty()) else { return Ok(AiMark::Nothing) };
        if part["thought"] == true {
            return Ok(AiMark::Reasoning);
        }
        self.text.push_str(text);
        Ok(AiMark::Answer)
    }

    /// The answer, unless no chunk held `candidates`. Gemini stops a call with `STOP`, which
    /// reads as `tool_calls` when the answer called a tool.
    fn done(self) -> Option<AiAnswer> {
        let called = !self.calls.is_empty();
        let finish_reason = match self.finish {
            Some(reason) if called && reason == "stop" => Some("tool_calls".to_owned()),
            other => other,
        };
        self.answered.then(|| AiAnswer {
            text: self.text,
            tool_calls: self.calls,
            contexts: Vec::new(),
            vectors: Vec::new(),
            logprobs: self.logprobs,
            finish_reason,
            usage: self.usage,
            model: self.model,
        })
    }
}

impl StreamRead for Read {
    fn message(&mut self, at: usize, message: &Map<String, Value>) -> Result<AiMark, AiMismatch> {
        let Some(data) = normalise::data(message) else { return Ok(AiMark::Nothing) };
        self.chunk(&format!("messages[{at}].data"), data)
    }

    fn answer(self) -> Result<AiAnswer, AiMismatch> {
        self.done().ok_or_else(|| AiMismatch::new("messages", "a chunk with `candidates`"))
    }
}

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
