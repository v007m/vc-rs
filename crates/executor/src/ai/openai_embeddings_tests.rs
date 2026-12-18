use serde_json::json;

use super::super::fixtures::{at, json, messages};
use super::super::{AiFormat, AiUsage};
use super::OpenaiEmbeddings;

#[test]
fn the_vectors_are_read_in_index_order_with_the_input_tokens() {
    let answer = OpenaiEmbeddings.whole(&json(include_str!("../../tests/fixtures/ai/openai-embeddings.json"))).unwrap();
    assert_eq!(OpenaiEmbeddings.name(), "openai-embeddings");
    assert_eq!(answer.vectors, [vec![0.6, 0.8, 0.0], vec![0.0, 1.0, 0.0]]);
    assert_eq!(answer.usage, AiUsage { input_tokens: Some(9), ..AiUsage::default() });
    assert_eq!((answer.text.as_str(), answer.model.as_deref()), ("", Some("text-embedding-3-small")));
    assert!(answer.logprobs.is_none() && answer.finish_reason.is_none());
}

#[test]
fn an_item_without_an_index_keeps_its_place() {
    let body = json!({"data": [{"embedding": [1]}, {"embedding": [2]}]});
    assert_eq!(OpenaiEmbeddings.whole(&body).unwrap().vectors, [vec![1.0], vec![2.0]]);
}

#[test]
fn an_error_missing_data_or_base64_vectors_are_mismatches() {
    let error = json!({"error": {"message": "Invalid model", "type": "invalid_request_error"}});
    assert_eq!(
        at(OpenaiEmbeddings.whole(&error).unwrap_err()),
        ("body.error".to_owned(), Some("Invalid model".to_owned()))
    );
    assert_eq!(at(OpenaiEmbeddings.whole(&json!({"object": "list"})).unwrap_err()).0, "body.data");
    let base64 = json!({"data": [{"index": 0, "embedding": [0.1]}, {"index": 1, "embedding": "AAAAAA=="}]});
    let mismatch = OpenaiEmbeddings.whole(&base64).unwrap_err();
    assert_eq!((mismatch.path.as_str(), mismatch.expected), ("body.data[1].embedding", "a list of numbers"));
}

#[test]
fn embeddings_are_never_streamed() {
    let stream = json!([{"event": "message", "data": {"data": []}}]);
    assert_eq!(at(OpenaiEmbeddings.stream(&messages(&stream)).unwrap_err()).0, "messages");
}
