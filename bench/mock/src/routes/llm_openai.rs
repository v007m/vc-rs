use axum::body::Bytes;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Json, Router};
use serde_json::{Value, json};

use super::llm::{self, Asked, Break, LlmQuery, Reply, TokenLogprob, ToolCall, Usage};
use super::llm_tools;

const CHAT_ID: &str = "chatcmpl-mock";
const RESPONSE_ID: &str = "resp_mock";
const MESSAGE_ID: &str = "msg_mock";
const REASONING_ID: &str = "rs_mock";
const FUNCTION_ID: &str = "fc_mock";
const CALL_ID: &str = "call_mock";

/// `POST /v1/chat/completions` and `POST /v1/responses`: `OpenAI`'s Chat Completions and Responses
/// apis, answering as [`Reply`] says, whole or with `"stream": true` streamed.
pub fn routes() -> Router {
    Router::new().route("/v1/chat/completions", routing::post(chat)).route("/v1/responses", routing::post(responses))
}

async fn chat(Query(query): Query<LlmQuery>, Json(body): Json<Value>) -> Response {
    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let steps = llm_tools::chat(&messages);
    if let Err(why) = steps.check() {
        return llm_tools::refused(&why);
    }
    if query.broken == Some(Break::Again) && steps.turns() > 0 {
        return llm::cut();
    }
    let reply = Reply::new(&Asked { body: &body, messages: &messages, steps: &steps }, &query);
    match (query.broken, reply.stream) {
        (Some(Break::Shape), stream) => llm::shapeless(stream),
        (_, false) => Json(chat_whole(&reply)).into_response(),
        (_, true) => llm::streamed(chat_events(&reply), query.delay),
    }
}

fn chat_whole(reply: &Reply) -> Value {
    let content = reply.tools.is_empty().then(|| reply.text());
    let message = json!({ "role": "assistant", "content": content });
    let reasoning = (!reply.reasoning.is_empty()).then(|| json!(reply.reasoning.concat()));
    let message = llm::set(message, "reasoning_content", reasoning);
    let calls = (!reply.tools.is_empty()).then(|| reply.tools.iter().map(chat_call).collect());
    let message = llm::set(message, "tool_calls", calls);
    let choice = json!({ "index": 0, "message": message, "finish_reason": chat_finish(reply) });
    let logprobs =
        reply.logprobs.as_ref().map(|logprobs| json!({ "content": chat_logprobs(logprobs), "refusal": null }));
    let choice = llm::set(choice, "logprobs", logprobs);
    let whole = json!({
        "id": CHAT_ID, "object": "chat.completion", "created": 0, "model": reply.model, "choices": [choice],
    });
    llm::set(whole, "usage", reply.usage.as_ref().map(chat_usage))
}

/// Chat's `logprobs.content`: each token with its logprob and `top_logprobs`.
fn chat_logprobs(logprobs: &[TokenLogprob]) -> Vec<Value> {
    let pair =
        |(token, logprob): &(String, f64)| json!({ "token": token, "logprob": logprob, "bytes": token.as_bytes() });
    let item = |logprob: &TokenLogprob| {
        let top: Vec<Value> = logprob.top.iter().map(pair).collect();
        json!({ "token": logprob.token, "logprob": logprob.logprob, "bytes": logprob.token.as_bytes(), "top_logprobs": top })
    };
    logprobs.iter().map(item).collect()
}

fn chat_call(call: &ToolCall) -> Value {
    json!({ "id": call.id(CALL_ID), "type": "function", "function": { "name": call.name, "arguments": call.args } })
}

const fn chat_finish(reply: &Reply) -> &'static str {
    if reply.tools.is_empty() { "stop" } else { "tool_calls" }
}

fn chat_usage(usage: &Usage) -> Value {
    json!({
        "prompt_tokens": usage.input,
        "completion_tokens": usage.output,
        "total_tokens": usage.input.saturating_add(usage.output),
        "prompt_tokens_details": { "cached_tokens": usage.cached },
        "completion_tokens_details": { "reasoning_tokens": usage.reasoning },
    })
}

/// A role chunk, the reasoning, the answer a token a chunk, each tool call, the finish, then the
/// usage in a chunk with no choices, and `[DONE]`.
fn chat_events(reply: &Reply) -> Vec<Bytes> {
    let mut events = vec![chunk(reply, &json!({ "role": "assistant", "content": "" }), None)];
    events.extend(reply.reasoning.iter().map(|text| chunk(reply, &json!({ "reasoning_content": text }), None)));
    events.extend(reply.tokens.iter().map(|token| chunk(reply, &json!({ "content": token }), None)));
    for call in &reply.tools {
        let opened = json!([{ "index": call.at, "id": call.id(CALL_ID), "type": "function", "function": { "name": call.name, "arguments": "" } }]);
        events.push(chunk(reply, &json!({ "tool_calls": opened }), None));
        let piece =
            |piece: &String| json!({ "tool_calls": [{ "index": call.at, "function": { "arguments": piece } }] });
        events.extend(call.pieces.iter().map(|text| chunk(reply, &piece(text), None)));
    }
    events.push(chunk(reply, &json!({}), Some(chat_finish(reply))));
    if let Some(usage) = &reply.usage {
        let last = json!({
            "id": CHAT_ID, "object": "chat.completion.chunk", "created": 0, "model": reply.model,
            "choices": [], "usage": chat_usage(usage),
        });
        events.push(llm::data(&last));
    }
    events.push(Bytes::from_static(llm::DONE.as_bytes()));
    events
}

fn chunk(reply: &Reply, delta: &Value, finish: Option<&str>) -> Bytes {
    llm::data(&json!({
        "id": CHAT_ID, "object": "chat.completion.chunk", "created": 0, "model": reply.model,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    }))
}

async fn responses(Query(query): Query<LlmQuery>, Json(body): Json<Value>) -> Response {
    let mut messages = match &body["input"] {
        Value::String(text) => vec![json!({ "role": "user", "content": text })],
        Value::Array(items) => items.clone(),
        _ => Vec::new(),
    };
    let steps = llm_tools::responses(&messages);
    if let Err(why) = steps.check() {
        return llm_tools::refused(&why);
    }
    messages.extend(body.get("instructions").map(|text| json!({ "role": "system", "content": text })));
    let reply = Reply::new(&Asked { body: &body, messages: &messages, steps: &steps }, &query);
    match (query.broken, reply.stream) {
        (Some(Break::Shape), stream) => llm::shapeless(stream),
        (_, false) => Json(response_whole(&reply)).into_response(),
        (_, true) => llm::streamed(response_events(&reply), query.delay),
    }
}

fn response_whole(reply: &Reply) -> Value {
    let whole = json!({
        "id": RESPONSE_ID, "object": "response", "created_at": 0, "status": "completed", "model": reply.model,
        "output": output(reply), "incomplete_details": null,
    });
    llm::set(whole, "usage", reply.usage.as_ref().map(response_usage))
}

/// The reasoning summary, then the message or each function call.
fn output(reply: &Reply) -> Vec<Value> {
    let summary = |text: String| json!([{ "type": "summary_text", "text": text }]);
    let reasoning = (!reply.reasoning.is_empty())
        .then(|| json!({ "type": "reasoning", "id": REASONING_ID, "summary": summary(reply.reasoning.concat()) }));
    let answers: Vec<Value> = if reply.tools.is_empty() {
        let content = json!([{ "type": "output_text", "text": reply.text(), "annotations": [] }]);
        vec![
            json!({ "type": "message", "id": MESSAGE_ID, "role": "assistant", "status": "completed", "content": content }),
        ]
    } else {
        reply.tools.iter().map(|call| function_call(call, &call.args, "completed")).collect()
    };
    reasoning.into_iter().chain(answers).collect()
}

fn function_call(call: &ToolCall, arguments: &str, status: &str) -> Value {
    json!({
        "type": "function_call", "id": call.id(FUNCTION_ID), "call_id": call.id(CALL_ID), "name": call.name,
        "arguments": arguments, "status": status,
    })
}

fn response_usage(usage: &Usage) -> Value {
    json!({
        "input_tokens": usage.input,
        "input_tokens_details": { "cached_tokens": usage.cached },
        "output_tokens": usage.output,
        "output_tokens_details": { "reasoning_tokens": usage.reasoning },
        "total_tokens": usage.input.saturating_add(usage.output),
    })
}

/// `response.created`, the reasoning summary's and the answer's deltas, each function call's
/// item and argument deltas, then `response.completed` with the whole response.
fn response_events(reply: &Reply) -> Vec<Bytes> {
    let created = json!({ "id": RESPONSE_ID, "object": "response", "created_at": 0, "status": "in_progress", "model": reply.model, "output": [] });
    let mut events = vec![llm::named(&json!({ "type": "response.created", "response": created }))];
    let summary = |delta: &&str| json!({ "type": "response.reasoning_summary_text.delta", "item_id": REASONING_ID, "output_index": 0, "summary_index": 0, "delta": delta });
    events.extend(reply.reasoning.iter().map(|delta| llm::named(&summary(delta))));
    let index = usize::from(!reply.reasoning.is_empty());
    let text = |delta: &String| json!({ "type": "response.output_text.delta", "item_id": MESSAGE_ID, "output_index": index, "content_index": 0, "delta": delta });
    events.extend(reply.tokens.iter().map(|delta| llm::named(&text(delta))));
    for call in &reply.tools {
        events.extend(function_events(call, index + call.at));
    }
    events.push(llm::named(&json!({ "type": "response.completed", "response": response_whole(reply) })));
    events
}

fn function_events(call: &ToolCall, index: usize) -> Vec<Bytes> {
    let item = function_call(call, "", "in_progress");
    let mut events =
        vec![llm::named(&json!({ "type": "response.output_item.added", "output_index": index, "item": item }))];
    let id = call.id(FUNCTION_ID);
    let delta = |delta: &String| json!({ "type": "response.function_call_arguments.delta", "item_id": id, "output_index": index, "delta": delta });
    events.extend(call.pieces.iter().map(|piece| llm::named(&delta(piece))));
    let done = json!({ "type": "response.function_call_arguments.done", "item_id": id, "output_index": index, "arguments": call.args });
    events.push(llm::named(&done));
    events
}
