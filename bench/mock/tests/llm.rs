//! The LLM routes (E4): `OpenAI`'s chat and responses apis and `Anthropic`'s messages api, whole and
//! streamed, with tool calls, reasoning, cached tokens and the break modes.

mod support;

use std::error::Error;
use std::time::{Duration, Instant};

use reqwest::Method;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};
use serde_json::{Value, json};
use support::{Mock, TestResult};

type Found<T> = Result<T, Box<dyn Error>>;

/// One event: its name, if it has one, and its data as JSON (`[DONE]` as a string).
type Event = (Option<String>, Value);

/// Five words of input (a two-word system prompt and `hello there world`), so the answer is
/// `echo: hello there world`, four tokens.
fn asked(model: &str, stream: bool) -> Value {
    json!({
        "model": model,
        "stream": stream,
        "messages": [{ "role": "system", "content": "Be brief." }, { "role": "user", "content": "hello there world" }],
    })
}

/// `body` with `key` set to `value`.
fn with(mut body: Value, key: &str, value: Value) -> Value {
    if let Value::Object(fields) = &mut body {
        drop(fields.insert(key.to_owned(), value));
    }
    body
}

/// Anthropic's shape: the system prompt beside the messages.
fn anthropic(model: &str, stream: bool) -> Value {
    json!({
        "model": model, "max_tokens": 64, "stream": stream, "system": "Be brief.",
        "messages": [{ "role": "user", "content": [{ "type": "text", "text": "hello there world" }] }],
    })
}

async fn whole(mock: &Mock, path: &str, body: &Value) -> Found<Value> {
    let response = mock.request(Method::POST, path).header(AUTHORIZATION, "Bearer sk-secret").json(body).send().await?;
    let text = response.text().await?;
    assert!(!text.contains("sk-secret"), "the mock never echoes auth");
    Ok(serde_json::from_str(&text)?)
}

async fn streamed(mock: &Mock, path: &str, body: &Value) -> Found<Vec<Event>> {
    let response = mock.request(Method::POST, path).json(body).send().await?;
    let kind = response.headers().get(CONTENT_TYPE).map(|value| value.as_bytes().to_vec());
    assert_eq!(kind.as_deref(), Some(&b"text/event-stream"[..]));
    let text = response.text().await?;
    Ok(text.split("\n\n").filter(|event| !event.is_empty()).map(event).collect())
}

fn event(text: &str) -> Event {
    let name = text.lines().find_map(|line| line.strip_prefix("event: ")).map(str::to_owned);
    let data = text.lines().find_map(|line| line.strip_prefix("data: ")).unwrap_or_default();
    (name, serde_json::from_str(data).unwrap_or_else(|_| Value::String(data.to_owned())))
}

/// The strings at `pointer` in each event's data, joined.
fn joined(events: &[Event], pointer: &str) -> String {
    events.iter().filter_map(|(_, data)| data.pointer(pointer).and_then(Value::as_str)).collect()
}

fn named<'e>(events: &'e [Event], name: &str) -> Vec<&'e Value> {
    events.iter().filter(|(found, _)| found.as_deref() == Some(name)).map(|(_, data)| data).collect()
}

#[tokio::test]
async fn chat_answers_with_the_echo_and_its_usage() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, "/v1/chat/completions", &asked("gpt-4o-mini", false)).await?;
    assert_eq!(answer["model"], "gpt-4o-mini");
    assert_eq!(answer["choices"][0]["message"]["content"], "echo: hello there world");
    assert_eq!(answer["choices"][0]["finish_reason"], "stop");
    let usage = json!({
        "prompt_tokens": 5, "completion_tokens": 4, "total_tokens": 9,
        "prompt_tokens_details": { "cached_tokens": 0 }, "completion_tokens_details": { "reasoning_tokens": 0 },
    });
    assert_eq!(answer["usage"], usage);
    let cached = whole(&mock, "/v1/chat/completions?cached=2", &asked("gpt-4o-mini", false)).await?;
    assert_eq!(cached["usage"]["prompt_tokens_details"]["cached_tokens"], 2);
    let clamped = whole(&mock, "/v1/chat/completions?cached=99", &asked("gpt-4o-mini", false)).await?;
    assert_eq!(clamped["usage"]["prompt_tokens_details"]["cached_tokens"], 5, "never more than the input");
    Ok(())
}

#[tokio::test]
async fn chat_streams_a_token_a_chunk_then_the_usage_and_done() -> TestResult {
    let mock = Mock::start().await?;
    let events = streamed(&mock, "/v1/chat/completions", &asked("gpt-4o-mini", true)).await?;
    assert_eq!(events[0].1["choices"][0]["delta"], json!({ "role": "assistant", "content": "" }));
    let tokens: Vec<&str> =
        events.iter().filter_map(|(_, data)| data.pointer("/choices/0/delta/content")?.as_str()).collect();
    assert_eq!(tokens, ["", "echo:", " hello", " there", " world"]);
    let finished: Vec<&Value> =
        events.iter().filter_map(|(_, data)| data.pointer("/choices/0/finish_reason")).collect();
    assert_eq!(finished.iter().filter(|reason| **reason == "stop").count(), 1);
    let last = &events[events.len() - 2].1;
    assert_eq!((&last["choices"], &last["usage"]["completion_tokens"]), (&json!([]), &json!(4)));
    assert_eq!(events.last().map(|(_, data)| data), Some(&json!("[DONE]")));
    Ok(())
}

#[tokio::test]
async fn chat_calls_the_first_tool_with_the_last_user_text() -> TestResult {
    let mock = Mock::start().await?;
    let tools = json!([{ "type": "function", "function": { "name": "search", "parameters": {} } }]);
    let answer = whole(&mock, "/v1/chat/completions", &with(asked("gpt-4o", false), "tools", tools.clone())).await?;
    let message = &answer["choices"][0]["message"];
    assert_eq!((&message["content"], &answer["choices"][0]["finish_reason"]), (&Value::Null, &json!("tool_calls")));
    let call = &message["tool_calls"][0];
    assert_eq!((&call["id"], &call["function"]["name"]), (&json!("call_mock"), &json!("search")));
    let args: Value = serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or_default())?;
    assert_eq!(args, json!({ "q": "hello there world" }));
    assert_eq!(answer["usage"]["completion_tokens"], 3, "the words of `q`");
    let events = streamed(&mock, "/v1/chat/completions", &with(asked("gpt-4o", true), "tools", tools)).await?;
    assert_eq!(joined(&events, "/choices/0/delta/tool_calls/0/function/arguments"), r#"{"q":"hello there world"}"#);
    assert_eq!(joined(&events, "/choices/0/delta/tool_calls/0/function/name"), "search");
    assert_eq!(joined(&events, "/choices/0/delta/content"), "", "no text beside the call");
    Ok(())
}

#[tokio::test]
async fn a_reasoning_model_thinks_before_it_answers() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, "/v1/chat/completions", &asked("o3-mini", false)).await?;
    assert_eq!(answer["choices"][0]["message"]["reasoning_content"], "Thinking it over.");
    assert_eq!(answer["usage"]["completion_tokens"], 6, "the output counts the reasoning");
    assert_eq!(answer["usage"]["completion_tokens_details"]["reasoning_tokens"], 2);
    let events = streamed(&mock, "/v1/chat/completions", &asked("o3-mini", true)).await?;
    let deltas: Vec<&Value> = events.iter().filter_map(|(_, data)| data.pointer("/choices/0/delta")).collect();
    assert_eq!(
        (deltas[1], deltas[2]),
        (&json!({ "reasoning_content": "Thinking" }), &json!({ "reasoning_content": " it over." }))
    );
    assert_eq!(deltas[3], &json!({ "content": "echo:" }));
    let plain = whole(&mock, "/v1/chat/completions", &asked("gpt-4o", false)).await?;
    assert!(plain["choices"][0]["message"].get("reasoning_content").is_none(), "`gpt-4o` does not think");
    Ok(())
}

#[tokio::test]
async fn break_usage_drops_the_usage_and_break_shape_answers_an_empty_object() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, "/v1/chat/completions?break=usage", &asked("gpt-4o", false)).await?;
    assert!(answer.get("usage").is_none());
    assert_eq!(answer["choices"][0]["message"]["content"], "echo: hello there world");
    let events = streamed(&mock, "/v1/chat/completions?break=usage", &asked("gpt-4o", true)).await?;
    assert!(events.iter().all(|(_, data)| data.get("usage").is_none()));
    for path in ["/v1/chat/completions?break=shape", "/v1/responses?break=shape", "/v1/messages?break=shape"] {
        assert_eq!(whole(&mock, path, &asked("gpt-4o", false)).await?, json!({}), "{path}");
        let events = streamed(&mock, path, &asked("gpt-4o", true)).await?;
        assert_eq!(events, [(None, json!({}))], "{path}");
    }
    Ok(())
}

#[tokio::test]
async fn delay_spaces_the_events() -> TestResult {
    let mock = Mock::start().await?;
    let started = Instant::now();
    let events = streamed(&mock, "/v1/chat/completions?delay=20", &asked("gpt-4o", true)).await?;
    let gaps = u32::try_from(events.len() - 1)?;
    assert!(started.elapsed() >= Duration::from_millis(20) * gaps, "{:?} for {gaps} gaps", started.elapsed());
    Ok(())
}

#[tokio::test]
async fn a_body_that_is_not_json_is_refused() -> TestResult {
    let mock = Mock::start().await?;
    let response = mock.request(Method::POST, "/v1/messages").body("not json").send().await?;
    assert!(response.status().is_client_error(), "{}", response.status());
    Ok(())
}

#[tokio::test]
async fn the_llm_routes_take_only_post() -> TestResult {
    let mock = Mock::start().await?;
    for path in ["/v1/chat/completions", "/v1/responses", "/v1/messages"] {
        let response = mock.get(path).send().await?;
        assert_eq!(response.status(), reqwest::StatusCode::METHOD_NOT_ALLOWED, "{path}");
    }
    Ok(())
}

#[tokio::test]
async fn responses_answers_its_input_and_instructions() -> TestResult {
    let mock = Mock::start().await?;
    let body = json!({ "model": "gpt-4.1", "instructions": "Be brief.", "input": "hello there world" });
    let answer = whole(&mock, "/v1/responses", &body).await?;
    assert_eq!((&answer["object"], &answer["status"]), (&json!("response"), &json!("completed")));
    let message = &answer["output"][0];
    assert_eq!(
        (&message["type"], &message["content"][0]["text"]),
        (&json!("message"), &json!("echo: hello there world"))
    );
    let usage = json!({
        "input_tokens": 5, "input_tokens_details": { "cached_tokens": 0 }, "output_tokens": 4,
        "output_tokens_details": { "reasoning_tokens": 0 }, "total_tokens": 9,
    });
    assert_eq!(answer["usage"], usage);
    let items = json!([{ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "hi" }] }]);
    let answer = whole(&mock, "/v1/responses", &json!({ "model": "o4-mini", "input": items })).await?;
    assert_eq!(answer["output"][0]["summary"][0]["text"], "Thinking it over.");
    assert_eq!(answer["output"][1]["content"][0]["text"], "echo: hi");
    Ok(())
}

#[tokio::test]
async fn responses_streams_named_events_and_function_calls() -> TestResult {
    let mock = Mock::start().await?;
    let body = json!({ "model": "o4-mini", "stream": true, "input": "hello there world" });
    let events = streamed(&mock, "/v1/responses", &body).await?;
    assert_eq!(events[0].0.as_deref(), Some("response.created"));
    let reasoning = named(&events, "response.reasoning_summary_text.delta");
    assert_eq!(reasoning.len(), 2);
    let text: String =
        named(&events, "response.output_text.delta").iter().filter_map(|data| data["delta"].as_str()).collect();
    assert_eq!(text, "echo: hello there world");
    let completed = named(&events, "response.completed");
    assert_eq!(completed[0]["response"]["usage"]["output_tokens"], 6);
    let tools = json!([{ "type": "function", "name": "lookup", "parameters": {} }]);
    let events = streamed(&mock, "/v1/responses", &with(body, "tools", tools)).await?;
    let added = named(&events, "response.output_item.added");
    assert_eq!((&added[0]["item"]["name"], &added[0]["item"]["call_id"]), (&json!("lookup"), &json!("call_mock")));
    let pieces: String = named(&events, "response.function_call_arguments.delta")
        .iter()
        .filter_map(|data| data["delta"].as_str())
        .collect();
    assert_eq!(json!(pieces), named(&events, "response.function_call_arguments.done")[0]["arguments"]);
    let done = &named(&events, "response.completed")[0]["response"]["output"][1];
    assert_eq!((&done["type"], &done["arguments"]), (&json!("function_call"), &json!(pieces)));
    Ok(())
}

#[tokio::test]
async fn tools_all_calls_each_declared_tool_in_order() -> TestResult {
    let mock = Mock::start().await?;
    let function = |name: &str| json!({ "type": "function", "function": { "name": name, "parameters": {} } });
    let tools = json!([function("search"), function("lookup")]);
    let body = with(asked("gpt-4o", false), "tools", tools.clone());
    let answer = whole(&mock, "/v1/chat/completions?tools=all", &body).await?;
    let calls = answer["choices"][0]["message"]["tool_calls"].as_array().cloned().unwrap_or_default();
    let named: Vec<(&Value, &Value)> = calls.iter().map(|call| (&call["id"], &call["function"]["name"])).collect();
    let expected = [(json!("call_mock"), json!("search")), (json!("call_mock_2"), json!("lookup"))];
    assert_eq!(named, expected.iter().map(|(id, name)| (id, name)).collect::<Vec<_>>());
    assert_eq!(answer["usage"]["completion_tokens"], 6, "the words of each `q`");
    let first = whole(&mock, "/v1/chat/completions", &body).await?;
    assert_eq!(first["choices"][0]["message"]["tool_calls"].as_array().map(Vec::len), Some(1), "the first alone");
    let events =
        streamed(&mock, "/v1/chat/completions?tools=all", &with(asked("gpt-4o", true), "tools", tools)).await?;
    assert_eq!(joined(&events, "/choices/0/delta/tool_calls/0/function/name"), "searchlookup", "a chunk per call");
    let second: String = events
        .iter()
        .filter_map(|(_, data)| data.pointer("/choices/0/delta/tool_calls/0"))
        .filter(|call| call["index"] == 1)
        .filter_map(|call| call.pointer("/function/arguments").and_then(Value::as_str))
        .collect();
    assert_eq!(second, r#"{"q":"hello there world"}"#);
    let declared = json!([{ "name": "search", "input_schema": {} }, { "name": "lookup", "input_schema": {} }]);
    let called =
        whole(&mock, "/v1/messages?tools=all", &with(anthropic("claude-haiku-4-5", false), "tools", declared)).await?;
    let blocks: Vec<&Value> = called["content"]
        .as_array()
        .map(|blocks| blocks.iter().map(|block| &block["id"]).collect())
        .unwrap_or_default();
    assert_eq!(blocks, [&json!("toolu_mock"), &json!("toolu_mock_2")]);
    Ok(())
}

#[tokio::test]
async fn messages_answers_with_anthropics_usage() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, "/v1/messages?cached=2&cacheWrite=1", &anthropic("claude-sonnet-4-5", false)).await?;
    assert_eq!(answer["content"], json!([{ "type": "text", "text": "echo: hello there world" }]));
    assert_eq!((&answer["stop_reason"], &answer["model"]), (&json!("end_turn"), &json!("claude-sonnet-4-5")));
    let usage = json!({
        "input_tokens": 2, "cache_read_input_tokens": 2, "cache_creation_input_tokens": 1, "output_tokens": 4,
    });
    assert_eq!(answer["usage"], usage, "the input leaves out the cached and written tokens");
    let tools = json!([{ "name": "search", "input_schema": { "type": "object" } }]);
    let called = whole(&mock, "/v1/messages", &with(anthropic("claude-haiku-4-5", false), "tools", tools)).await?;
    let block =
        json!({ "type": "tool_use", "id": "toolu_mock", "name": "search", "input": { "q": "hello there world" } });
    assert_eq!((&called["content"], &called["stop_reason"]), (&json!([block]), &json!("tool_use")));
    Ok(())
}

#[tokio::test]
async fn messages_streams_its_blocks_between_start_and_stop() -> TestResult {
    let mock = Mock::start().await?;
    let events = streamed(&mock, "/v1/messages", &anthropic("claude-sonnet-4-5", true)).await?;
    let names: Vec<&str> = events.iter().filter_map(|(name, _)| name.as_deref()).collect();
    let mut expected = vec!["message_start", "ping", "content_block_start"];
    expected.extend(["content_block_delta"; 4]);
    expected.extend(["content_block_stop", "message_delta", "message_stop"]);
    assert_eq!(names, expected);
    assert_eq!(joined(&events, "/delta/text"), "echo: hello there world");
    assert_eq!(events[0].1["message"]["usage"]["input_tokens"], 5);
    let delta = named(&events, "message_delta")[0];
    assert_eq!(
        delta,
        &json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn", "stop_sequence": null }, "usage": { "output_tokens": 4 } })
    );
    let broken = streamed(&mock, "/v1/messages?break=usage", &anthropic("claude-sonnet-4-5", true)).await?;
    assert!(broken[0].1["message"].get("usage").is_none());
    assert!(named(&broken, "message_delta")[0].get("usage").is_none());
    Ok(())
}

#[tokio::test]
async fn a_thinking_model_streams_its_thinking_then_the_tool_call() -> TestResult {
    let mock = Mock::start().await?;
    let tools = json!([{ "name": "search", "input_schema": { "type": "object" } }]);
    let events =
        streamed(&mock, "/v1/messages", &with(anthropic("claude-opus-4-thinking", true), "tools", tools)).await?;
    let starts = named(&events, "content_block_start");
    assert_eq!(
        (&starts[0]["content_block"]["type"], &starts[1]["content_block"]["type"]),
        (&json!("thinking"), &json!("tool_use"))
    );
    assert_eq!(starts[1]["index"], 1);
    assert_eq!(joined(&events, "/delta/thinking"), "Thinking it over.");
    assert_eq!(joined(&events, "/delta/signature"), "mock-signature");
    let args: Value = serde_json::from_str(&joined(&events, "/delta/partial_json"))?;
    assert_eq!(args, json!({ "q": "hello there world" }));
    assert_eq!(named(&events, "message_delta")[0]["delta"]["stop_reason"], "tool_use");
    assert_eq!(
        named(&events, "message_delta")[0]["usage"]["output_tokens"],
        5,
        "three words of `q` and two of thinking"
    );
    Ok(())
}
