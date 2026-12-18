use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::llm::{self, Asked, Break, LlmQuery, Reply, TokenLogprob, Usage};
use super::llm_tools;

/// `?alt=sse`: stream server-sent events instead of a JSON array of chunks.
#[derive(Deserialize)]
struct Alt {
    alt: Option<String>,
}

/// `POST /v1beta/models/{model}:generateContent` and `…:streamGenerateContent`: Gemini's api,
/// answering as [`Reply`] says. The model and method share one path segment, split at `:`.
/// `systemInstruction` counts as input; the tools are each `tools[].functionDeclarations[]`.
pub fn routes() -> Router {
    Router::new().route("/v1beta/models/{call}", routing::post(generate))
}

async fn generate(
    Path(call): Path<String>,
    queries: (Query<LlmQuery>, Query<Alt>),
    Json(body): Json<Value>,
) -> Response {
    let (Query(query), Query(alt)) = queries;
    let Some((model, method)) = call.split_once(':') else { return StatusCode::NOT_FOUND.into_response() };
    let stream = match method {
        "generateContent" => false,
        "streamGenerateContent" => true,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let sse = stream && alt.alt.as_deref() == Some("sse");
    let steps = llm_tools::gemini(body["contents"].as_array().map_or(&[][..], Vec::as_slice));
    if let Err(why) = steps.check() {
        return llm_tools::refused(&why);
    }
    let (asked, messages) = (asked(model, stream, &body), messages(&body));
    let reply = Reply::new(&Asked { body: &asked, messages: &messages, steps: &steps }, &query);
    match query.broken {
        Some(Break::Shape) => llm::shapeless(sse),
        _ if sse => llm::streamed(chunks(&reply).iter().map(llm::data).collect(), query.delay),
        _ if stream => Json(chunks(&reply)).into_response(),
        _ => Json(whole(&reply)).into_response(),
    }
}

/// The request as [`Reply`] reads one: the model from the path and the declared tools' names.
fn asked(model: &str, stream: bool, body: &Value) -> Value {
    let groups = body["tools"].as_array().map_or(&[][..], Vec::as_slice);
    let declared = groups.iter().filter_map(|group| group["functionDeclarations"].as_array()).flatten();
    let names: Vec<Value> = declared.filter_map(|tool| tool.get("name")).map(|name| json!({ "name": name })).collect();
    llm::set(json!({ "model": model, "stream": stream }), "tools", Some(json!(names)))
}

/// `contents` and `systemInstruction` as messages, each its parts.
fn messages(body: &Value) -> Vec<Value> {
    let contents = body["contents"].as_array().map_or(&[][..], Vec::as_slice);
    let turn = |content: &Value| json!({ "role": content["role"], "content": content["parts"] });
    let system = body.get("systemInstruction").map(|system| json!({ "role": "system", "content": system["parts"] }));
    contents.iter().map(turn).chain(system).collect()
}

/// The whole answer: the thoughts, then the text or the calls, in one candidate.
fn whole(reply: &Reply) -> Value {
    let thought = (!reply.reasoning.is_empty()).then(|| json!({ "text": reply.reasoning.concat(), "thought": true }));
    let answers = if reply.tools.is_empty() { vec![json!({ "text": reply.text() })] } else { calls(reply) };
    let parts: Vec<Value> = thought.into_iter().chain(answers).collect();
    let mut whole = finished(reply, chunk(reply, &parts));
    if let (Some(candidate), Some(logprobs)) = (whole.pointer_mut("/candidates/0"), &reply.logprobs) {
        *candidate = llm::set(candidate.take(), "logprobsResult", Some(logprobs_result(logprobs)));
    }
    whole
}

/// Gemini's `logprobsResult`: each chosen token, and the top candidates at its place.
fn logprobs_result(logprobs: &[TokenLogprob]) -> Value {
    let candidate = |(token, logprob): &(String, f64)| json!({ "token": token, "logProbability": logprob });
    let chosen: Vec<Value> =
        logprobs.iter().map(|logprob| candidate(&(logprob.token.clone(), logprob.logprob))).collect();
    let top: Vec<Value> = logprobs
        .iter()
        .map(|logprob| json!({ "candidates": logprob.top.iter().map(candidate).collect::<Vec<_>>() }))
        .collect();
    json!({ "topCandidates": top, "chosenCandidates": chosen })
}

/// A chunk per thought, per token or per call; the last also finishes and counts.
fn chunks(reply: &Reply) -> Vec<Value> {
    let thoughts = reply.reasoning.iter().map(|text| json!({ "text": text, "thought": true }));
    let answers: Vec<Value> = if reply.tools.is_empty() {
        reply.tokens.iter().map(|token| json!({ "text": token })).collect()
    } else {
        calls(reply)
    };
    let mut chunks: Vec<Value> = thoughts.chain(answers).map(|part| chunk(reply, &[part])).collect();
    if let Some(last) = chunks.pop() {
        chunks.push(finished(reply, last));
    }
    chunks
}

/// A `functionCall` part per call.
fn calls(reply: &Reply) -> Vec<Value> {
    reply.tools.iter().map(|call| json!({ "functionCall": { "name": call.name, "args": { "q": call.q } } })).collect()
}

fn chunk(reply: &Reply, parts: &[Value]) -> Value {
    json!({
        "candidates": [{ "content": { "parts": parts, "role": "model" }, "index": 0 }],
        "modelVersion": reply.model,
    })
}

/// `chunk` with `finishReason` `STOP` and the usage.
fn finished(reply: &Reply, mut chunk: Value) -> Value {
    if let Some(candidate) = chunk.pointer_mut("/candidates/0") {
        *candidate = llm::set(candidate.take(), "finishReason", Some(json!("STOP")));
    }
    llm::set(chunk, "usageMetadata", reply.usage.as_ref().map(usage_of))
}

/// Gemini's usage: `candidatesTokenCount` leaves out the thoughts; the thought and cached counts
/// are sent only when there are some.
fn usage_of(usage: &Usage) -> Value {
    let some = |count: u64| (count > 0).then(|| json!(count));
    let meta = json!({
        "promptTokenCount": usage.input,
        "candidatesTokenCount": usage.output.saturating_sub(usage.reasoning),
        "totalTokenCount": usage.input.saturating_add(usage.output),
    });
    let meta = llm::set(meta, "thoughtsTokenCount", some(usage.reasoning));
    llm::set(meta, "cachedContentTokenCount", some(usage.cached))
}
