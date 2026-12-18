use serde_json::json;

use super::super::fixtures::{at, json, marks, messages};
use super::super::{AiFormat, AiMark, AiUsage};
use super::Gemini;

#[test]
fn a_whole_answer_joins_its_text_parts_and_leaves_the_thoughts_out() {
    let answer = Gemini.whole(&json(include_str!("../../tests/fixtures/ai/gemini-whole.json"))).unwrap();
    assert_eq!(Gemini.name(), "gemini");
    assert_eq!(answer.text, "The capital of France is Paris.");
    assert_eq!((answer.finish_reason.as_deref(), answer.model.as_deref()), (Some("stop"), Some("gemini-2.5-flash")));
    let usage = AiUsage {
        input_tokens: Some(1210),
        output_tokens: Some(47),
        cached_tokens: Some(1024),
        cache_write_tokens: None,
        reasoning_tokens: Some(40),
    };
    assert_eq!(answer.usage, usage, "output counts the thoughts too");
}

#[test]
fn whole_function_calls_are_parts_and_finish_as_tool_calls() {
    let answer = Gemini.whole(&json(include_str!("../../tests/fixtures/ai/gemini-tools.json"))).unwrap();
    let calls: Vec<_> =
        answer.tool_calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (city, empty) = (json!({"city": "Paris"}), json!({}));
    assert_eq!(calls, [(None, "weather", &city), (Some("fc-clock"), "clock", &empty)]);
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("", Some("tool_calls")));
    assert_eq!((answer.usage.input_tokens, answer.usage.output_tokens), (Some(60), Some(12)));
}

#[test]
fn finish_reasons_read_as_the_normalised_names() {
    let body = |reason: &str| json!({"candidates": [{"content": {"parts": []}, "finishReason": reason}]});
    let finish = |reason| Gemini.whole(&body(reason)).unwrap().finish_reason;
    assert_eq!(finish("MAX_TOKENS").as_deref(), Some("length"));
    assert_eq!(finish("SAFETY").as_deref(), Some("content_filter"));
    assert_eq!(finish("RECITATION").as_deref(), Some("content_filter"));
    assert_eq!(finish("MALFORMED_FUNCTION_CALL").as_deref(), Some("MALFORMED_FUNCTION_CALL"));
    let blocked = json!({"promptFeedback": {"blockReason": "SAFETY"}});
    let blocked = Gemini.whole(&blocked).unwrap();
    assert_eq!((blocked.text.as_str(), blocked.finish_reason.as_deref()), ("", Some("content_filter")));
}

#[test]
fn a_whole_body_that_does_not_fit_is_a_mismatch() {
    assert_eq!(at(Gemini.whole(&json!({"answer": "hi"})).unwrap_err()).0, "body.candidates");
    assert_eq!(at(Gemini.whole(&json!({"candidates": "hi"})).unwrap_err()).0, "body.candidates");
    let error = json!({"error": {"code": 429, "message": "Resource exhausted", "status": "RESOURCE_EXHAUSTED"}});
    assert_eq!(at(Gemini.whole(&error).unwrap_err()), ("body.error".to_owned(), Some("Resource exhausted".to_owned())));
    let nameless = json!({"candidates": [{"content": {"parts": [{"text": "a"}, {"functionCall": {"args": {}}}]}}]});
    let nameless = at(Gemini.whole(&nameless).unwrap_err()).0;
    assert_eq!(nameless, "body.candidates[0].content.parts[1].functionCall.name");
}

#[test]
fn a_stream_is_rebuilt_from_its_chunks_and_each_chunk_marked() {
    let stream = json(include_str!("../../tests/fixtures/ai/gemini-stream.json"));
    let streamed = Gemini.stream(&messages(&stream)).unwrap();
    let answer = &streamed.answer;
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("echo: hello", Some("length")));
    let usage = AiUsage {
        input_tokens: Some(5),
        output_tokens: Some(4),
        cached_tokens: Some(3),
        cache_write_tokens: None,
        reasoning_tokens: Some(2),
    };
    assert_eq!(answer.usage, usage, "the last chunk's counts");
    let expected = [marks(1, AiMark::Reasoning), marks(2, AiMark::Answer), marks(1, AiMark::Nothing)];
    assert_eq!(streamed.marks, expected.concat(), "an empty text part carries nothing");
}

#[test]
fn a_streamed_call_is_one_part_and_a_chunk_with_text_and_thought_marks_the_answer() {
    let call = json!({"functionCall": {"name": "weather", "args": {"city": "Paris"}}});
    let chunk = json!({"candidates": [{"content": {"parts": [{"text": "hm", "thought": true}, call]}}]});
    let streamed = Gemini.stream(&messages(&json!([{"data": chunk}]))).unwrap();
    assert_eq!(streamed.marks, [AiMark::Answer]);
    assert_eq!(streamed.answer.tool_calls.len(), 1);
    assert_eq!(streamed.answer.finish_reason, None, "no chunk finished");
}

#[test]
fn a_stream_that_does_not_fit_is_a_mismatch() {
    let shapeless = json!([{"event": "message", "data": {"answer": "hi"}}]);
    assert_eq!(at(Gemini.stream(&messages(&shapeless)).unwrap_err()).0, "messages");
    let first = json!({"candidates": [{"content": {"parts": [{"text": "a"}]}}]});
    let error = json!({"error": {"code": 500, "message": "Internal"}});
    let failed = at(Gemini.stream(&messages(&json!([{"data": first}, {"data": error}]))).unwrap_err());
    assert_eq!(failed, ("messages[1].data.error".to_owned(), Some("Internal".to_owned())));
}

#[test]
fn a_whole_answer_carries_its_chosen_tokens_and_their_top_candidates() {
    let answer = Gemini.whole(&json(include_str!("../../tests/fixtures/ai/gemini-logprobs.json"))).unwrap();
    assert_eq!(answer.text, "Same facts, one missing.\nVerdict: partial");
    let logprobs = answer.logprobs.unwrap();
    let last = logprobs.last().unwrap();
    assert_eq!((logprobs.len(), last.token.as_str(), last.top.len()), (5, " partial", 3));
    let plain = Gemini.whole(&json(include_str!("../../tests/fixtures/ai/gemini-whole.json"))).unwrap();
    assert_eq!(plain.logprobs, None);
}
