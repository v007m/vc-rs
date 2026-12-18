//! A format plugin's `format/read` answer as the normalised answer (D1435, D1436): one reader per
//! field. A `mismatch` is V5143 in the built-in formats' wording; anything that is not an
//! answer is V5158, naming the first field that is wrong.

use serde_json::{Map, Value};
use vc_diagnostics::Code;
use vc_model::Failure;

use super::super::{AiAnswer, AiToolCall, AiUsage, logprobs, normalise};
use crate::score::kind;

/// The answer `result` holds, as `plugin` read it in the format `format`.
///
/// # Errors
///
/// V5143 with the plugin's path, expectation and provider message when it answered a
/// `mismatch`; V5158 when `result` is not an answer.
pub fn answer((format, plugin): (&str, &str), result: &Value) -> Result<AiAnswer, Failure> {
    let malformed = |why: String| {
        let message = format!("plugin `{plugin}`'s `format/read` answer is not an answer: {why}");
        Failure::new(message).with_code(Code::V5158.to_string())
    };
    let object = result.as_object().ok_or_else(|| malformed(format!("it is {}, not an object", kind(result))))?;
    if let Some(mismatch) = object.get("mismatch") {
        let said = mismatched(mismatch).map_err(malformed)?;
        let message = format!("The response does not fit `ai.format: {format}`: {said}");
        return Err(Failure::new(message).with_code(Code::V5143.to_string()));
    }
    read(object).map_err(malformed)
}

/// Every field of an answer object, each by its own reader.
fn read(object: &Map<String, Value>) -> Result<AiAnswer, String> {
    let finish = optional_text(object, "finishReason")?;
    Ok(AiAnswer {
        text: optional_text(object, "text")?.unwrap_or_default(),
        tool_calls: tool_calls(object.get("toolCalls"))?,
        contexts: list_of(object.get("contexts"), "contexts")?.to_vec(),
        vectors: vectors(object.get("vectors"))?,
        logprobs: token_logprobs(object.get("logprobs"))?,
        finish_reason: finish.and_then(|raw| normalise::finish(&Value::String(raw))),
        usage: usage(object.get("usage"))?,
        model: optional_text(object, "model")?,
    })
}

/// `` `body[0]`: expected a list; the provider said: quota `` from a `mismatch` object.
fn mismatched(mismatch: &Value) -> Result<String, String> {
    let fields = mismatch.as_object().ok_or_else(|| format!("`mismatch` is {}, not a map", kind(mismatch)))?;
    let path = text_at(fields.get("path"), "mismatch.path")?.ok_or("`mismatch.path` is not text")?;
    let expected = text_at(fields.get("expected"), "mismatch.expected")?.ok_or("`mismatch.expected` is not text")?;
    let said = text_at(fields.get("message"), "mismatch.message")?.map(|said| format!("; the provider said: {said}"));
    Ok(format!("`{path}`: expected {expected}{}", said.unwrap_or_default()))
}

/// The text at `key`; `None` when it is absent or null.
fn optional_text(object: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    text_at(object.get(key), key)
}

/// The text `value` is, at `path`; `None` when it is absent or null.
fn text_at(value: Option<&Value>, path: &str) -> Result<Option<String>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(other) => Err(format!("`{path}` is {}, not text", kind(other))),
    }
}

/// The tool calls, each `{name, id?, args?}`, its `args` parsed as the built-ins parse them.
fn tool_calls(calls: Option<&Value>) -> Result<Vec<AiToolCall>, String> {
    let calls = list_of(calls, "toolCalls")?;
    calls.iter().enumerate().map(|(at, call)| tool_call(at, call)).collect()
}

fn tool_call(at: usize, call: &Value) -> Result<AiToolCall, String> {
    let fields = call.as_object().ok_or_else(|| format!("`toolCalls[{at}]` is {}, not a map", kind(call)))?;
    let path = |key: &str| format!("toolCalls[{at}].{key}");
    let name = text_at(fields.get("name"), &path("name"))?.ok_or_else(|| format!("`{}` is not text", path("name")))?;
    let id = text_at(fields.get("id"), &path("id"))?;
    Ok(AiToolCall { id, name, args: normalise::args(fields.get("args").unwrap_or(&Value::Null)) })
}

/// The embeddings, each a list of numbers.
fn vectors(vectors: Option<&Value>) -> Result<Vec<Vec<f64>>, String> {
    let vectors = list_of(vectors, "vectors")?;
    let vector = |(at, vector): (usize, &Value)| {
        let numbers = vector.as_array().map(|numbers| numbers.iter().map(Value::as_f64).collect::<Option<Vec<_>>>());
        numbers.flatten().ok_or_else(|| format!("`vectors[{at}]` is not a list of numbers"))
    };
    vectors.iter().enumerate().map(vector).collect()
}

/// The answer tokens' log probabilities, in the `openai-chat` shape `[{token, logprob, top_logprobs}]`.
fn token_logprobs(logprobs: Option<&Value>) -> Result<Option<Vec<logprobs::TokenLogprob>>, String> {
    match logprobs {
        None | Some(Value::Null) => Ok(None),
        Some(list) => logprobs::openai(list)
            .map(Some)
            .ok_or_else(|| "`logprobs` is not a list of `{token, logprob, top_logprobs}`".to_owned()),
    }
}

/// The token counts, each a whole number or null.
fn usage(usage: Option<&Value>) -> Result<AiUsage, String> {
    let counts = match usage {
        None | Some(Value::Null) => return Ok(AiUsage::default()),
        Some(Value::Object(counts)) => counts,
        Some(other) => return Err(format!("`usage` is {}, not a map", kind(other))),
    };
    let count = |key: &str| match counts.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| format!("`usage.{key}` is not a whole number")),
    };
    Ok(AiUsage {
        input_tokens: count("inputTokens")?,
        output_tokens: count("outputTokens")?,
        cached_tokens: count("cachedTokens")?,
        cache_write_tokens: count("cacheWriteTokens")?,
        reasoning_tokens: count("reasoningTokens")?,
    })
}

/// The list `value` is; empty when it is absent or null.
fn list_of<'v>(value: Option<&'v Value>, key: &str) -> Result<&'v [Value], String> {
    match value {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(other) => Err(format!("`{key}` is {}, not a list", kind(other))),
    }
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod tests;
