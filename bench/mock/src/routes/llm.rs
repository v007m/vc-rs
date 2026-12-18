//! What the mock's LLM routes share (E4, D1171–D1177): what a request asks, the deterministic
//! [`Reply`] to it, and server-sent event framing. The answer is `echo: <the last user text>`,
//! a token per word, so a test can assert exact texts, counts and timings. A judge's prompt gets a
//! verdict ([`Judged`]), a simulated user's its scripted line ([`super::llm_user`]) and a
//! rewriter's its five rewrites ([`super::llm_paraphrase`]).

use std::io;
use std::time::Duration;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::{Value, json};

use super::llm_judge::Judged;
pub use super::llm_judge::TokenLogprob;
use super::llm_tools::{Next, Steps};
use super::{llm_paraphrase, llm_user};

/// The two reasoning deltas a thinking model sends before its answer.
pub const REASONING: [&str; 2] = ["Thinking", " it over."];

/// The end of an `OpenAI` stream.
pub const DONE: &str = "data: [DONE]\n\n";

const fn five() -> u64 {
    5
}

/// `?cached=n` and `?cacheWrite=n` set the cached and cache-written input tokens (clamped to
/// the input), `?delay=ms` the pause between streamed events (5 when unset), `?tools=` which
/// tools are called ([`Tools`]), and `?break=usage` or `?break=shape` break the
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

/// Which tools `?tools=` calls: the first declared (the default) or `all`, in order; `chain`
/// calls the k-th declared tool in the k-th turn of a loop, `forever` calls the first in every
/// turn, `unknown` calls one no request declares (E8, D1369). After a loop's results, every mode
/// but `chain` and `forever` answers `done: <the results>` ([`super::llm_tools`]).
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tools {
    #[default]
    First,
    All,
    Chain,
    Forever,
    Unknown,
}

/// What a request asks: its body, its conversation as messages (a system prompt included), and
/// its tool steps.
pub struct Asked<'a> {
    pub body: &'a Value,
    pub messages: &'a [Value],
    pub steps: &'a Steps,
}

/// How `?break=` breaks an answer: `usage` leaves the usage out, `shape` answers `{}`, and
/// `again` (Chat Completions) drops the connection in the body of any turn after tool results,
/// so a loop's second send fails mid-conversation.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Break {
    Usage,
    Shape,
    Again,
}

/// The answer to a request, before a provider's route frames it.
pub struct Reply {
    pub model: String,
    pub stream: bool,
    /// The answer's text, a token per word: `echo:`, ` hello`, ` world`. Empty for a tool call.
    pub tokens: Vec<String>,
    /// [`REASONING`] for a thinking model (`o` and a digit, or `…-thinking`), else empty.
    pub reasoning: Vec<&'static str>,
    /// The calls: none without `tools`, else as `?tools=` and the conversation say ([`Tools`]).
    pub tools: Vec<ToolCall>,
    /// `None` under `?break=usage`.
    pub usage: Option<Usage>,
    /// A judge answer's logprobs under `?logprobs=spread`, a token each.
    pub logprobs: Option<Vec<TokenLogprob>>,
}

/// A call a request with `tools` gets: to a declared tool, with `{"q": <the last user text>}`.
pub struct ToolCall {
    /// How many turns of tool calls came before it in the conversation.
    pub turn: usize,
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
    /// The reply to `asked`: a tool call, or the answer to the user's line or to the results.
    pub fn new(asked: &Asked<'_>, query: &LlmQuery) -> Self {
        let (body, messages) = (asked.body, asked.messages);
        let model = body["model"].as_str().unwrap_or("mock").to_owned();
        let last = last_user(messages);
        let reasoning = if thinks(&model) { REASONING.to_vec() } else { Vec::new() };
        let names = tool_names(body);
        let (tools, said) = match asked.steps.next(&names, query.tools) {
            Next::Fresh => {
                let said = llm_user::said(messages).or_else(|| llm_paraphrase::said(messages));
                (fresh(&names, query.tools), said.unwrap_or_else(|| format!("echo: {last}")))
            }
            Next::Call(called) => (called, String::new()),
            Next::Say(text) => (Vec::new(), text),
        };
        let turn = asked.steps.turns();
        let tools: Vec<ToolCall> =
            tools.iter().enumerate().map(|(at, name)| ToolCall::new((turn, at), name, &last)).collect();
        let (tokens, logprobs) = match Judged::of(messages, query) {
            Some(judged) if tools.is_empty() => (judged.tokens, judged.logprobs),
            _ if tools.is_empty() => (tokens(&said), None),
            _ => (Vec::new(), None),
        };
        let usage = Usage::of(messages, (answered(&tokens, &tools), reasoning.len()), query);
        Self { model, stream: body["stream"].as_bool().unwrap_or(false), tokens, reasoning, tools, usage, logprobs }
    }

    /// The answer's text.
    pub fn text(&self) -> String {
        self.tokens.concat()
    }
}

impl Usage {
    /// The counts of an answer of `output` words to `messages`, with `reasoning` tokens; `None`
    /// under `?break=usage`.
    fn of(messages: &[Value], (output, reasoning): (u64, usize), query: &LlmQuery) -> Option<Self> {
        let input = messages.iter().map(|message| words(&text(&message["content"]))).sum::<u64>();
        let cached = query.cached.min(input);
        let reasoned = count(reasoning);
        let usage = Self {
            input,
            output: output.saturating_add(reasoned),
            cached,
            cache_write: query.cache_write.min(input.saturating_sub(cached)),
            reasoning: reasoned,
        };
        (query.broken != Some(Break::Usage)).then_some(usage)
    }
}

/// The words of an answer: its tokens, or each tool call's `q`.
fn answered(tokens: &[String], tools: &[ToolCall]) -> u64 {
    if tools.is_empty() { count(tokens.len()) } else { tools.iter().map(|call| words(&call.q)).sum() }
}

/// The tools a user's line gets: none, the first declared, or `all`.
fn fresh(names: &[&str], tools: Tools) -> Vec<String> {
    let called = if tools == Tools::All { names.len() } else { names.len().min(1) };
    names.iter().take(called).map(|name| (*name).to_owned()).collect()
}

impl ToolCall {
    fn new((turn, at): (usize, usize), name: &str, q: &str) -> Self {
        let args = json!({ "q": q }).to_string();
        let pieces =
            args.split_at_checked(5).map_or_else(|| vec![args.clone()], |(a, b)| vec![a.to_owned(), b.to_owned()]);
        Self { turn, at, name: name.to_owned(), q: q.to_owned(), args, pieces }
    }

    /// Its ID: `base` for the first call, `base_2` for the second and so on; in a loop's later
    /// turns `base_t<turn>_<n>`, so no two calls of a conversation share one.
    pub fn id(&self, base: &str) -> String {
        match (self.turn, self.at) {
            (0, 0) => base.to_owned(),
            (0, at) => format!("{base}_{}", at + 1),
            (turn, at) => format!("{base}_t{turn}_{}", at + 1),
        }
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

/// An answer whose body breaks off: the connection drops before it ends.
pub fn cut() -> Response {
    let body = stream::once(async { Err::<Bytes, io::Error>(io::Error::other("the mock cut the answer")) });
    (StatusCode::OK, Body::from_stream(body)).into_response()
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

/// `answer` a token per word.
fn tokens(answer: &str) -> Vec<String> {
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
