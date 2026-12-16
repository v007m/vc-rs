use axum::body::Bytes;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::llm::{self, Break, LlmQuery, Reply, Usage};

const MESSAGE_ID: &str = "msg_mock";
const TOOL_ID: &str = "toolu_mock";
const SIGNATURE: &str = "mock-signature";

/// `POST /v1/messages`: Anthropic's Messages api, answering as [`Reply`] says, whole or with
/// `"stream": true` streamed. The `system` prompt counts as input.
pub fn routes() -> Router {
    Router::new().route("/v1/messages", routing::post(messages))
}

async fn messages(Query(query): Query<LlmQuery>, Json(body): Json<Value>) -> Response {
    let mut messages = body["messages"].as_array().cloned().unwrap_or_default();
    messages.extend(body.get("system").map(|system| json!({ "role": "system", "content": system })));
    let reply = Reply::new(&body, &messages, &query);
    match (query.broken, reply.stream) {
        (Some(Break::Shape), stream) => llm::shapeless(stream),
        (_, false) => Json(whole(&reply)).into_response(),
        (_, true) => llm::streamed(events(&reply), query.delay),
    }
}

fn whole(reply: &Reply) -> Value {
    let thinking = (!reply.reasoning.is_empty())
        .then(|| json!({ "type": "thinking", "thinking": reply.reasoning.concat(), "signature": SIGNATURE }));
    let answer = reply.tool.as_ref().map_or_else(
        || json!({ "type": "text", "text": reply.text() }),
        |call| json!({ "type": "tool_use", "id": TOOL_ID, "name": call.name, "input": { "q": call.q } }),
    );
    let content: Vec<Value> = thinking.into_iter().chain([answer]).collect();
    let message = message(reply, &content);
    let message = llm::set(message, "stop_reason", Some(json!(stop_reason(reply))));
    llm::set(message, "usage", reply.usage.as_ref().map(|usage| usage_of(usage, usage.output)))
}

fn message(reply: &Reply, content: &[Value]) -> Value {
    json!({
        "id": MESSAGE_ID, "type": "message", "role": "assistant", "model": reply.model, "content": content,
        "stop_reason": null, "stop_sequence": null,
    })
}

const fn stop_reason(reply: &Reply) -> &'static str {
    if reply.tool.is_some() { "tool_use" } else { "end_turn" }
}

/// Anthropic's usage: `input_tokens` leaves out the cached and cache-written tokens.
fn usage_of(usage: &Usage, output: u64) -> Value {
    let input = usage.input.saturating_sub(usage.cached).saturating_sub(usage.cache_write);
    json!({
        "input_tokens": input,
        "cache_read_input_tokens": usage.cached,
        "cache_creation_input_tokens": usage.cache_write,
        "output_tokens": output,
    })
}

/// `message_start` (its usage counting one output token, as the real api's does), a `ping`, the
/// thinking block, the text or `tool_use` block, `message_delta` with the stop reason and the
/// output tokens, then `message_stop`.
fn events(reply: &Reply) -> Vec<Bytes> {
    let start = llm::set(message(reply, &[]), "usage", reply.usage.as_ref().map(|usage| usage_of(usage, 1)));
    let mut events =
        vec![llm::named(&json!({ "type": "message_start", "message": start })), llm::named(&json!({ "type": "ping" }))];
    let mut index = 0;
    if !reply.reasoning.is_empty() {
        let mut deltas: Vec<Value> =
            reply.reasoning.iter().map(|text| json!({ "type": "thinking_delta", "thinking": text })).collect();
        deltas.push(json!({ "type": "signature_delta", "signature": SIGNATURE }));
        events.extend(block(index, &json!({ "type": "thinking", "thinking": "" }), &deltas));
        index = 1;
    }
    events.extend(answer_block(reply, index));
    let delta =
        json!({ "type": "message_delta", "delta": { "stop_reason": stop_reason(reply), "stop_sequence": null } });
    let output = reply.usage.as_ref().map(|usage| json!({ "output_tokens": usage.output }));
    events.push(llm::named(&llm::set(delta, "usage", output)));
    events.push(llm::named(&json!({ "type": "message_stop" })));
    events
}

fn answer_block(reply: &Reply, index: usize) -> Vec<Bytes> {
    reply.tool.as_ref().map_or_else(
        || {
            let deltas: Vec<Value> =
                reply.tokens.iter().map(|token| json!({ "type": "text_delta", "text": token })).collect();
            block(index, &json!({ "type": "text", "text": "" }), &deltas)
        },
        |call| {
            let start = json!({ "type": "tool_use", "id": TOOL_ID, "name": call.name, "input": {} });
            let deltas: Vec<Value> =
                call.pieces.iter().map(|piece| json!({ "type": "input_json_delta", "partial_json": piece })).collect();
            block(index, &start, &deltas)
        },
    )
}

/// A content block: its start, its deltas and its stop.
fn block(index: usize, start: &Value, deltas: &[Value]) -> Vec<Bytes> {
    let opened = json!({ "type": "content_block_start", "index": index, "content_block": start });
    let mut events = vec![llm::named(&opened)];
    let delta = |delta: &Value| llm::named(&json!({ "type": "content_block_delta", "index": index, "delta": delta }));
    events.extend(deltas.iter().map(delta));
    events.push(llm::named(&json!({ "type": "content_block_stop", "index": index })));
    events
}
