//! `custom`: an answer read at the block's `paths`, written as `body.match` keys are, without `$`
//! (D860, D1173). It reads whole bodies only.

use serde_json::{Map, Value};
use vc_model::{AiFormatName, AiPaths, AiSpec, Path, Segment, ToolCallPaths, UsagePaths};

use super::normalise;
use super::{AiAnswer, AiFormat, AiMismatch, AiStreamed, AiToolCall, AiUsage};

/// Reads a body at the paths its api's block names.
#[derive(Debug)]
pub struct Custom {
    paths: Option<AiPaths>,
}

impl Custom {
    /// The format of `spec`'s `paths`; the compiler leaves them out when `text` is missing.
    #[must_use]
    pub fn new(spec: &AiSpec) -> Self {
        Self { paths: spec.paths.clone() }
    }
}

impl AiFormat for Custom {
    fn name(&self) -> &'static str {
        AiFormatName::Custom.key()
    }

    fn whole(&self, body: &Value) -> Result<AiAnswer, AiMismatch> {
        let paths =
            self.paths.as_ref().ok_or_else(|| AiMismatch::new("ai.paths", "the paths a custom answer is at"))?;
        Ok(AiAnswer {
            text: text(body, &paths.text)?,
            tool_calls: paths.tool_calls.as_ref().map_or_else(|| Ok(Vec::new()), |each| calls(body, each))?,
            contexts: found(body, paths.contexts.as_ref()).map_or_else(Vec::new, listed),
            vectors: found(body, paths.vectors.as_ref())
                .map_or_else(|| Ok(Vec::new()), |found| vectors(&found, paths.vectors.as_ref()))?,
            logprobs: None,
            finish_reason: found(body, paths.finish_reason.as_ref()).as_ref().and_then(normalise::finish),
            usage: usage(body, &paths.usage),
            model: found(body, paths.model.as_ref()).and_then(|model| model.as_str().map(str::to_owned)),
        })
    }

    fn stream(&self, _: &[&Map<String, Value>]) -> Result<AiStreamed, AiMismatch> {
        Err(AiMismatch::new("messages", "a whole body: a custom format reads no stream"))
    }
}

/// The value at `path` in `value`; `None` without a path, or when it is missing or null.
fn found(value: &Value, path: Option<&Path>) -> Option<Value> {
    vc_template::select("", value, &path?.segments).ok().filter(|found| !found.is_null())
}

/// A list's items, or one value as a list of it.
fn listed(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        one => vec![one],
    }
}

/// The text at `path`: a string, or the strings of a `[*]` match joined.
fn text(body: &Value, path: &Path) -> Result<String, AiMismatch> {
    let mismatch = || AiMismatch::new(format!("body{}", vc_template::path_text(&path.segments)), "the answer's text");
    match found(body, Some(path)).ok_or_else(mismatch)? {
        Value::String(text) => Ok(text),
        Value::Array(parts) => parts.iter().map(|part| part.as_str().ok_or_else(mismatch)).collect(),
        _ => Err(mismatch()),
    }
}

/// The vectors at `path`: a list of lists of numbers, one per text sent (D1243).
fn vectors(found: &Value, path: Option<&Path>) -> Result<Vec<Vec<f64>>, AiMismatch> {
    let segments = path.map_or(&[][..], |path| &path.segments[..]);
    let mismatch = || AiMismatch::new(format!("body{}", vc_template::path_text(segments)), "a list of vectors");
    let vector = |item: &Value| item.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>();
    found.as_array().ok_or_else(mismatch)?.iter().map(|item| vector(item).ok_or_else(mismatch)).collect()
}

/// The calls `each` finds, each read at the other paths; a call without a name is a mismatch.
fn calls(body: &Value, paths: &ToolCallPaths) -> Result<Vec<AiToolCall>, AiMismatch> {
    let each = found(body, Some(&paths.each)).map_or_else(Vec::new, listed);
    let list = match paths.each.segments.split_last() {
        Some((Segment::All, list)) => list,
        _ => &paths.each.segments[..],
    };
    let place = |at: usize| {
        let (list, name) = (vc_template::path_text(list), vc_template::path_text(&paths.name.segments));
        AiMismatch::new(format!("body{list}[{at}]{name}"), "a tool's name")
    };
    let call = |(at, item): (usize, &Value)| {
        let name = found(item, Some(&paths.name)).and_then(|name| name.as_str().map(str::to_owned));
        let args = normalise::args(&found(item, Some(&paths.args)).unwrap_or(Value::Null));
        let id = found(item, paths.id.as_ref()).and_then(|id| id.as_str().map(str::to_owned));
        Ok(AiToolCall { id, name: name.ok_or_else(|| place(at))?, args })
    };
    each.iter().enumerate().map(call).collect()
}

/// Each count at its path; a count with no path, or none there, is null.
fn usage(body: &Value, paths: &UsagePaths) -> AiUsage {
    let count = |path: &Option<Path>| found(body, path.as_ref()).and_then(|count| count.as_u64());
    AiUsage {
        input_tokens: count(&paths.input_tokens),
        output_tokens: count(&paths.output_tokens),
        cached_tokens: count(&paths.cached_tokens),
        cache_write_tokens: count(&paths.cache_write_tokens),
        reasoning_tokens: count(&paths.reasoning_tokens),
    }
}

#[cfg(test)]
#[path = "custom_tests.rs"]
mod tests;
