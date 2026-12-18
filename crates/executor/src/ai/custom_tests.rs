use serde_json::json;
use vc_model::{AiFormatName, AiPaths, AiSpec, Path, Segment, ToolCallPaths, UsagePaths};

use super::super::fixtures::{at, json, messages};
use super::super::{AiFormat, AiUsage};
use super::Custom;

/// A path as a `paths` key writes it: `steps[*].tool`.
fn path(text: &str) -> Path {
    let segment = |part: &str| match part {
        "*" => Segment::All,
        _ => part.parse().map_or_else(|_| Segment::Key(part.to_owned()), Segment::Index),
    };
    let parts = text.split(['.', '[', ']']).filter(|part| !part.is_empty());
    Path { segments: parts.map(segment).collect() }
}

fn rag() -> Custom {
    let tool_calls =
        ToolCallPaths { each: path("steps[*]"), name: path("tool"), args: path("input"), id: Some(path("ref")) };
    let usage = UsagePaths {
        input_tokens: Some(path("meta.in")),
        output_tokens: Some(path("meta.out")),
        cached_tokens: Some(path("meta.cached")),
        cache_write_tokens: Some(path("meta.written")),
        reasoning_tokens: None,
    };
    let paths = AiPaths {
        text: path("answer"),
        finish_reason: Some(path("status")),
        contexts: Some(path("sources[*].text")),
        model: Some(path("engine")),
        vectors: None,
        tool_calls: Some(tool_calls),
        usage,
    };
    Custom::new(&AiSpec { format: AiFormatName::Custom, price: None, paths: Some(paths), plugin: None })
}

#[test]
fn a_custom_answer_is_read_at_its_paths() {
    let answer = rag().whole(&json(include_str!("../../tests/fixtures/ai/custom-rag.json"))).unwrap();
    assert_eq!(rag().name(), "custom");
    assert_eq!(answer.text, "Refunds take 5 days.");
    assert_eq!((answer.finish_reason.as_deref(), answer.model.as_deref()), (Some("length"), Some("rag-v3")));
    let contexts = [json!("Refunds are paid within 5 working days."), json!("Card refunds may take longer.")];
    assert_eq!(answer.contexts, contexts);
    let usage =
        AiUsage { input_tokens: Some(120), output_tokens: Some(9), cached_tokens: Some(100), ..AiUsage::default() };
    assert_eq!(answer.usage, usage, "a count whose path finds nothing is null");
}

#[test]
fn custom_tool_calls_are_each_read_and_their_json_text_parsed() {
    let answer = rag().whole(&json(include_str!("../../tests/fixtures/ai/custom-rag.json"))).unwrap();
    let calls: Vec<_> =
        answer.tool_calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (search, rerank) = (json!({"q": "refund time"}), json!({"top": 2}));
    assert_eq!(calls, [(Some("s1"), "search", &search), (None, "rerank", &rerank)]);
}

#[test]
fn text_may_be_joined_and_missing_parts_are_empty() {
    let body = json!({"answer": ["Refunds ", "take 5 days."], "sources": {"text": "one source"}});
    let answer = rag().whole(&body).unwrap();
    assert_eq!(answer.text, "Refunds take 5 days.");
    assert!(answer.tool_calls.is_empty() && answer.finish_reason.is_none() && answer.model.is_none());
    assert_eq!(answer.usage, AiUsage::default());
}

#[test]
fn a_custom_body_that_does_not_fit_is_a_mismatch() {
    assert_eq!(at(rag().whole(&json!({"status": "stop"})).unwrap_err()).0, "body.answer");
    assert_eq!(at(rag().whole(&json!({"answer": 42})).unwrap_err()).0, "body.answer");
    assert_eq!(at(rag().whole(&json!({"answer": ["a", 1]})).unwrap_err()).0, "body.answer");
    let nameless = json!({"answer": "ok", "steps": [{"tool": "search"}, {"input": "{}"}]});
    assert_eq!(at(rag().whole(&nameless).unwrap_err()).0, "body.steps[1].tool");
    let pathless = Custom::new(&AiSpec { format: AiFormatName::Custom, price: None, paths: None, plugin: None });
    assert_eq!(at(pathless.whole(&json!({})).unwrap_err()).0, "ai.paths");
}

#[test]
fn a_custom_format_reads_no_stream() {
    let stream = json!([{"event": "message", "data": {"answer": "hi"}}]);
    assert_eq!(at(rag().stream(&messages(&stream)).unwrap_err()).0, "messages");
}

/// A `custom` embeddings server's format: its answer text is a `note`, its vectors at `paths.vectors`.
fn embeddings(vectors: &str) -> Custom {
    let paths = AiPaths {
        text: path("note"),
        finish_reason: None,
        contexts: None,
        model: None,
        vectors: Some(path(vectors)),
        tool_calls: None,
        usage: UsagePaths::default(),
    };
    Custom::new(&AiSpec { format: AiFormatName::Custom, price: None, paths: Some(paths), plugin: None })
}

#[test]
fn custom_vectors_are_read_at_their_path_one_list_per_text() {
    let body = json!({"note": "", "results": [{"vector": [0.6, 0.8]}, {"vector": [1, 0]}]});
    let answer = embeddings("results[*].vector").whole(&body).unwrap();
    assert_eq!(answer.vectors, [vec![0.6, 0.8], vec![1.0, 0.0]]);
    let whole = embeddings("vectors").whole(&json!({"note": "", "vectors": [[1.0], [2.0]]})).unwrap();
    assert_eq!(whole.vectors, [vec![1.0], vec![2.0]]);
    assert!(rag().whole(&json!({"answer": "ok"})).unwrap().vectors.is_empty(), "no path, no vectors");
    assert!(embeddings("vectors").whole(&json!({"note": ""})).unwrap().vectors.is_empty(), "nothing there");
}

#[test]
fn custom_vectors_that_are_not_lists_of_numbers_are_a_mismatch() {
    let format = embeddings("vectors");
    for vectors in [json!("x"), json!([1.0, 2.0]), json!([["a"]])] {
        let mismatch = format.whole(&json!({"note": "", "vectors": vectors})).unwrap_err();
        assert_eq!((mismatch.path.as_str(), mismatch.expected), ("body.vectors", "a list of vectors"));
    }
}
