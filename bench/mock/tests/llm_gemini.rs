//! The Gemini LLM route (E4, D1181): `generateContent` and `streamGenerateContent`, as a JSON
//! array or with `?alt=sse` as events, with tool calls, thoughts, cached tokens and the breaks.

mod support;

use std::error::Error;

use reqwest::Method;
use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use support::{Mock, TestResult};

type Found<T> = Result<T, Box<dyn Error>>;

const FLASH: &str = "/v1beta/models/gemini-2.5-flash";

/// Five words of input (a two-word system instruction and `hello there world`).
fn asked() -> Value {
    json!({
        "systemInstruction": { "parts": [{ "text": "Be brief." }] },
        "contents": [{ "role": "user", "parts": [{ "text": "hello there world" }] }],
    })
}

fn with_tool() -> Value {
    let mut body = asked();
    body["tools"] = json!([{ "functionDeclarations": [{ "name": "search", "parameters": { "type": "object" } }] }]);
    body
}

async fn post(mock: &Mock, path: &str, body: &Value) -> Found<reqwest::Response> {
    Ok(mock.request(Method::POST, path).header("x-goog-api-key", "secret-key").json(body).send().await?)
}

async fn whole(mock: &Mock, path: &str, body: &Value) -> Found<Value> {
    let response = post(mock, path, body).await?;
    let text = response.text().await?;
    assert!(!text.contains("secret-key"), "the mock never echoes the key");
    Ok(serde_json::from_str(&text)?)
}

/// Each `data:` event's JSON.
async fn events(mock: &Mock, path: &str, body: &Value) -> Found<Vec<Value>> {
    let response = post(mock, path, body).await?;
    let kind = response.headers().get(CONTENT_TYPE).map(|value| value.as_bytes().to_vec());
    assert_eq!(kind.as_deref(), Some(&b"text/event-stream"[..]));
    let text = response.text().await?;
    let data = text.split("\n\n").filter_map(|event| event.strip_prefix("data: "));
    Ok(data.map(serde_json::from_str).collect::<Result<_, _>>()?)
}

/// The strings at `pointer` in each chunk, joined.
fn joined(chunks: &[Value], pointer: &str) -> String {
    chunks.iter().filter_map(|chunk| chunk.pointer(pointer).and_then(Value::as_str)).collect()
}

#[tokio::test]
async fn generate_content_answers_with_the_echo_and_its_usage() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, &format!("{FLASH}:generateContent?cached=2"), &asked()).await?;
    let candidate = &answer["candidates"][0];
    assert_eq!(candidate["content"], json!({ "parts": [{ "text": "echo: hello there world" }], "role": "model" }));
    assert_eq!((&candidate["finishReason"], &answer["modelVersion"]), (&json!("STOP"), &json!("gemini-2.5-flash")));
    let usage = json!({
        "promptTokenCount": 5, "candidatesTokenCount": 4, "totalTokenCount": 9, "cachedContentTokenCount": 2,
    });
    assert_eq!(answer["usageMetadata"], usage, "no thoughts count without thoughts");
    Ok(())
}

#[tokio::test]
async fn a_tool_is_called_with_one_function_call_part() -> TestResult {
    let mock = Mock::start().await?;
    let answer = whole(&mock, &format!("{FLASH}:generateContent"), &with_tool()).await?;
    let parts = &answer["candidates"][0]["content"]["parts"];
    assert_eq!(parts, &json!([{ "functionCall": { "name": "search", "args": { "q": "hello there world" } } }]));
    assert_eq!(answer["usageMetadata"]["candidatesTokenCount"], 3, "the words of `q`");
    Ok(())
}

#[tokio::test]
async fn tools_all_calls_each_declared_function_in_order() -> TestResult {
    let mock = Mock::start().await?;
    let mut body = asked();
    let declared = json!([{ "name": "search" }, { "name": "lookup" }]);
    body["tools"] = json!([{ "functionDeclarations": declared }]);
    let answer = whole(&mock, &format!("{FLASH}:generateContent?tools=all"), &body).await?;
    let parts = answer["candidates"][0]["content"]["parts"].as_array().cloned().unwrap_or_default();
    let names: Vec<&Value> = parts.iter().map(|part| &part["functionCall"]["name"]).collect();
    assert_eq!(names, [&json!("search"), &json!("lookup")]);
    Ok(())
}

#[tokio::test]
async fn sse_streams_a_chunk_per_thought_and_token_and_the_last_finishes() -> TestResult {
    let mock = Mock::start().await?;
    let model = "/v1beta/models/gemini-2.5-pro-thinking:streamGenerateContent?alt=sse";
    let chunks = events(&mock, model, &asked()).await?;
    assert_eq!(chunks.len(), 6, "two thoughts and four tokens");
    let thoughts: Vec<&Value> =
        chunks.iter().map(|chunk| &chunk["candidates"][0]["content"]["parts"][0]["thought"]).collect();
    assert_eq!(thoughts[..3], [&json!(true), &json!(true), &Value::Null]);
    assert_eq!(joined(&chunks[2..], "/candidates/0/content/parts/0/text"), "echo: hello there world");
    let finishes = chunks.iter().filter(|chunk| chunk["candidates"][0].get("finishReason").is_some()).count();
    assert_eq!((finishes, &chunks[5]["candidates"][0]["finishReason"]), (1, &json!("STOP")));
    let usage = &chunks[5]["usageMetadata"];
    assert_eq!((&usage["candidatesTokenCount"], &usage["thoughtsTokenCount"]), (&json!(4), &json!(2)));
    assert!(chunks[..5].iter().all(|chunk| chunk.get("usageMetadata").is_none()));
    Ok(())
}

#[tokio::test]
async fn without_alt_sse_a_stream_is_a_json_array_of_chunks() -> TestResult {
    let mock = Mock::start().await?;
    let chunks = whole(&mock, &format!("{FLASH}:streamGenerateContent"), &with_tool()).await?;
    let chunks = chunks.as_array().cloned().unwrap_or_default();
    assert_eq!(chunks.len(), 1, "the call is one part in one chunk");
    assert_eq!(chunks[0]["candidates"][0]["content"]["parts"][0]["functionCall"]["name"], "search");
    Ok(())
}

#[tokio::test]
async fn breaks_and_unknown_methods() -> TestResult {
    let mock = Mock::start().await?;
    let broken = whole(&mock, &format!("{FLASH}:generateContent?break=usage"), &asked()).await?;
    assert!(broken.get("usageMetadata").is_none());
    assert_eq!(whole(&mock, &format!("{FLASH}:generateContent?break=shape"), &asked()).await?, json!({}));
    let shapeless = events(&mock, &format!("{FLASH}:streamGenerateContent?alt=sse&break=shape"), &asked()).await?;
    assert_eq!(shapeless, [json!({})]);
    for path in [format!("{FLASH}:countTokens"), FLASH.to_owned()] {
        assert_eq!(post(&mock, &path, &asked()).await?.status(), 404);
    }
    assert_eq!(mock.get(&format!("{FLASH}:generateContent")).send().await?.status(), 405);
    Ok(())
}
