//! What the mock's LLM routes share (E4, D1171–D1177): what a request asks, the deterministic
//! [`Reply`] to it, and server-sent event framing. The answer is `echo: <the last user text>`,
//! a token per word, so a test can assert exact texts, counts and timings.

use std::io;
use std::time::Duration;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};

use super::llm_judge::Judged;
pub use super::llm_judge::TokenLogprob;

/// The two reasoning deltas a thinking model sends before its answer.
pub const REASONING: [&str; 2] = ["Thinking", " it over."];

/// The end of an `OpenAI` stream.
pub const DONE: &str = "data: [DONE]\n\n";

const fn five() -> u64 {
    5
}

/// `?cached=n` and `?cacheWrite=n` set the cached and cache-written input tokens (clamped to
/// the input), `?delay=ms` the pause between streamed events (5 when unset), `?tools=all` calls
/// every declared tool rather than the first, and `?break=usage` or `?break=shape` break the
/// answer. A judge prompt reads `?judge=` and `?logprobs=spread` ([`Judged`]).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmQuery {
    #[serde(default)]
    cached: u64,
    #[serde(default)]
    cache_write: u64,
    #[serde(default = "five")]
    pub delay: u64,
    #[serde(default)]
    tools: Tools,
    #[serde(rename = "break")]
    pub broken: Option<Break>,
    /// The fake judge's verdict: `pass` when unset.
    pub judge: Option<String>,
    /// `spread` adds a judge answer's logprobs.
    pub logprobs: Option<String>,
}

/// Which declared tools `?tools=` calls: the first (the default) or `all`, in order.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tools {
    #[default]
    First,
    All,
}

/// How `?break=` breaks an answer: `usage` leaves the usage out, `shape` answers `{}`.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Break {
    Usage,
    Shape,
}

/// The answer to a request, before a provider's route frames it.
pub struct Reply {
    pub model: String,
    pub stream: bool,
    /// The answer's text, a token per word: `echo:`, ` hello`, ` world`. Empty for a tool call.
    pub tokens: Vec<String>,
    /// [`REASONING`] for a thinking model (`o` and a digit, or `…-thinking`), else empty.
    pub reasoning: Vec<&'static str>,
    /// The calls: none without `tools`, else the first tool's, or each tool's under `?tools=all`.
    pub tools: Vec<ToolCall>,
    /// `None` under `?break=usage`.
    pub usage: Option<Usage>,
    /// A judge answer's logprobs under `?logprobs=spread`, a token each.
    pub logprobs: Option<Vec<TokenLogprob>>,
}

/// A call a request with `tools` gets: to a declared tool, with `{"q": <the last user text>}`.
pub struct ToolCall {
    /// Its place among the calls, from 0.
    pub at: usize,
    pub name: String,
    pub q: String,
    /// The arguments as JSON text.
    pub args: String,
    /// `args` in the two pieces a stream sends.
    pub pieces: Vec<String>,
}

/// The token counts: `input` is every message's words, of which `cached` and `cache_write`
/// are part; `output` is the answer's words (or the words of each tool call's `q`) plus `reasoning`.
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

impl Reply {
    /// The reply to `body`, whose `messages` hold the conversation, a system prompt included.
    pub fn new(body: &Value, messages: &[Value], query: &LlmQuery) -> Self {
        let model = body["model"].as_str().unwrap_or("mock").to_owned();
        let last = last_user(messages);
        let reasoning = if thinks(&model) { REASONING.to_vec() } else { Vec::new() };
        let names = tool_names(body);
        let called = if query.tools == Tools::All { names.len() } else { names.len().min(1) };
        let tools: Vec<ToolCall> =
            names.into_iter().take(called).enumerate().map(|(at, name)| ToolCall::new(at, name, &last)).collect();
        let judged = Judged::of(messages, query);
        let (tokens, logprobs) = match judged {
            Some(judged) if tools.is_empty() => (judged.tokens, judged.logprobs),
            _ if tools.is_empty() => (tokens(&last), None),
            _ => (Vec::new(), None),
        };
        let answered =
            if tools.is_empty() { count(tokens.len()) } else { tools.iter().map(|call| words(&call.q)).sum() };
        let input = messages.iter().map(|message| words(&text(&message["content"]))).sum::<u64>();
        let cached = query.cached.min(input);
        let reasoned = count(reasoning.len());
        let usage = Usage {
            input,
            output: answered.saturating_add(reasoned),
            cached,
            cache_write: query.cache_write.min(input.saturating_sub(cached)),
            reasoning: reasoned,
        };
        let usage = (query.broken != Some(Break::Usage)).then_some(usage);
        Self { model, stream: body["stream"].as_bool().unwrap_or(false), tokens, reasoning, tools, usage, logprobs }
    }

    /// The answer's text.
    pub fn text(&self) -> String {
        self.tokens.concat()
    }
}

impl ToolCall {
    fn new(at: usize, name: &str, q: &str) -> Self {
        let args = json!({ "q": q }).to_string();
        let pieces =
            args.split_at_checked(5).map_or_else(|| vec![args.clone()], |(a, b)| vec![a.to_owned(), b.to_owned()]);
        Self { at, name: name.to_owned(), q: q.to_owned(), args, pieces }
    }

    /// Its ID: `base` for the first call, `base_2` for the second and so on.
    pub fn id(&self, base: &str) -> String {
        if self.at == 0 { base.to_owned() } else { format!("{base}_{}", self.at + 1) }
    }
}

/// `object` with `key` set when there is a `value`.
pub fn set(mut object: Value, key: &str, value: Option<Value>) -> Value {
    if let (Value::Object(fields), Some(value)) = (&mut object, value) {
        drop(fields.insert(key.to_owned(), value));
    }
    object
}

/// `?break=shape`'s answer: `{}`, or a stream of one `data: {}` event.
pub fn shapeless(stream: bool) -> Response {
    if stream { streamed(vec![data(&json!({}))], 0) } else { Json(json!({})).into_response() }
}

/// An unnamed event.
pub fn data(value: &Value) -> Bytes {
    Bytes::from(format!("data: {value}\n\n"))
}

/// An event named `name`.
fn event(name: &str, value: &Value) -> Bytes {
    Bytes::from(format!("event: {name}\ndata: {value}\n\n"))
}

/// An event named by its data's `type`, as the Responses and Messages apis send them.
pub fn named(value: &Value) -> Bytes {
    event(value["type"].as_str().unwrap_or_default(), value)
}

/// `events` as a `text/event-stream` body, `delay` ms apart.
pub fn streamed(events: Vec<Bytes>, delay: u64) -> Response {
    let pause = Duration::from_millis(delay);
    let body = stream::iter(events.into_iter().enumerate()).then(move |(i, event)| async move {
        if i > 0 {
            tokio::time::sleep(pause).await;
        }
        Ok::<Bytes, io::Error>(event)
    });
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream")),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
    ];
    (headers, Body::from_stream(body)).into_response()
}

/// A message's text: a string, or its parts' texts (`OpenAI` parts, `Anthropic` blocks) joined.
pub fn text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => {
            let texts: Vec<&str> =
                parts.iter().filter_map(|part| part.as_str().or_else(|| part["text"].as_str())).collect();
            texts.join(" ")
        }
        _ => String::new(),
    }
}

fn last_user(messages: &[Value]) -> String {
    let users = messages.iter().rev().filter(|message| message["role"] == "user");
    users.map(|message| text(&message["content"])).find(|text| !text.trim().is_empty()).unwrap_or_default()
}

/// The declared tools' names, in order: `OpenAI` chat nests each under `function`, the others do
/// not.
fn tool_names(body: &Value) -> Vec<&str> {
    let tools = body["tools"].as_array().map_or(&[][..], Vec::as_slice);
    tools.iter().filter_map(|tool| tool["function"]["name"].as_str().or_else(|| tool["name"].as_str())).collect()
}

fn thinks(model: &str) -> bool {
    let o_series = model.strip_prefix('o').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    o_series || model.ends_with("-thinking")
}

fn tokens(last: &str) -> Vec<String> {
    let answer = format!("echo: {last}");
    let mut words = answer.split_whitespace();
    let first = words.next().map(str::to_owned);
    first.into_iter().chain(words.map(|word| format!(" {word}"))).collect()
}

fn words(text: &str) -> u64 {
    count(text.split_whitespace().count())
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}
