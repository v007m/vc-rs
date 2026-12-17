use serde_json::json;

use super::super::fixtures::{at, json, marks, messages};
use super::super::{AiFormat, AiMark, AiUsage};
use super::OpenaiResponses;

#[test]
fn a_whole_answer_joins_its_output_text_and_leaves_the_reasoning_out() {
    let body = json(include_str!("../../tests/fixtures/ai/openai-responses-whole.json"));
    let answer = OpenaiResponses.whole(&body).unwrap();
    assert_eq!(OpenaiResponses.name(), "openai-responses");
    assert_eq!(answer.text, "The capital of France is Paris.");
    assert_eq!((answer.finish_reason.as_deref(), answer.model.as_deref()), (Some("stop"), Some("o4-mini-2025-04-16")));
    let usage = AiUsage {
        input_tokens: Some(328),
        output_tokens: Some(52),
        cached_tokens: Some(256),
        cache_write_tokens: None,
        reasoning_tokens: Some(40),
    };
    assert_eq!(answer.usage, usage);
    assert!(answer.tool_calls.is_empty() && answer.contexts.is_empty());
}

#[test]
fn whole_function_calls_carry_their_call_id_and_parsed_arguments() {
    let answer = OpenaiResponses.whole(&json(include_str!("../../tests/fixtures/ai/openai-responses-tools.json")));
    let answer = answer.unwrap();
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("", Some("tool_calls")));
    let calls: Vec<_> =
        answer.tool_calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (weather, empty) = (json!({"location": "Boston, MA", "unit": "celsius"}), json!({}));
    let expected = [
        (Some("call_unLAR8MvFNptuiZK6K6HCy5k"), "get_current_weather", &weather),
        (Some("call_clock"), "clock", &empty),
    ];
    assert_eq!(calls, expected);
    assert_eq!((answer.usage.cached_tokens, answer.usage.reasoning_tokens), (None, Some(0)));
}

#[test]
fn an_incomplete_response_finishes_by_its_reason() {
    let body = |reason: &str| json!({"status": "incomplete", "incomplete_details": {"reason": reason}, "output": [], "error": null});
    let finish = |reason| OpenaiResponses.whole(&body(reason)).unwrap().finish_reason;
    assert_eq!(finish("max_output_tokens").as_deref(), Some("length"));
    assert_eq!(finish("content_filter").as_deref(), Some("content_filter"));
    let cancelled = json!({"status": "cancelled", "output": []});
    assert_eq!(OpenaiResponses.whole(&cancelled).unwrap().finish_reason.as_deref(), Some("cancelled"));
}

#[test]
fn a_whole_body_that_does_not_fit_is_a_mismatch() {
    assert_eq!(at(OpenaiResponses.whole(&json!({})).unwrap_err()).0, "body.output");
    let failed = json!({"status": "failed", "output": [], "error": {"code": "server_error", "message": "Try again"}});
    let failed = at(OpenaiResponses.whole(&failed).unwrap_err());
    assert_eq!(failed, ("body.error".to_owned(), Some("Try again".to_owned())));
    let nameless = json!({"output": [{"type": "function_call", "call_id": "c", "arguments": "{}"}]});
    assert_eq!(at(OpenaiResponses.whole(&nameless).unwrap_err()).0, "body.output[0].name");
}

#[test]
fn a_stream_is_rebuilt_from_its_deltas_and_each_event_marked() {
    let stream = json(include_str!("../../tests/fixtures/ai/openai-responses-stream.json"));
    let streamed = OpenaiResponses.stream(&messages(&stream)).unwrap();
    let answer = &streamed.answer;
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("echo: hello", Some("stop")));
    assert_eq!(answer.model.as_deref(), Some("o4-mini-2025-04-16"));
    let usage = answer.usage;
    assert_eq!((usage.input_tokens, usage.output_tokens, usage.cached_tokens), (Some(5), Some(4), Some(2)));
    assert_eq!(usage.reasoning_tokens, Some(2));
    let expected = [
        marks(3, AiMark::Nothing),
        marks(2, AiMark::Reasoning),
        marks(2, AiMark::Nothing),
        marks(2, AiMark::Answer),
        marks(2, AiMark::Nothing),
    ];
    assert_eq!(streamed.marks, expected.concat(), "created, items that are not calls and `.done` carry nothing");
}

#[test]
fn streamed_function_calls_are_joined_by_output_index_and_a_cut_off_stream_keeps_them() {
    let stream = json(include_str!("../../tests/fixtures/ai/openai-responses-stream-tools.json"));
    let streamed = OpenaiResponses.stream(&messages(&stream)).unwrap();
    let calls = &streamed.answer.tool_calls;
    let read: Vec<_> = calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (city, cut) = (json!({"city": "Paris"}), json!("{\"tz\":"));
    assert_eq!(read, [(Some("call_weather"), "weather", &city), (Some("call_clock"), "clock", &cut)]);
    assert_eq!(streamed.answer.finish_reason, None, "no `response.completed` came");
    assert_eq!(streamed.answer.usage, AiUsage::default());
    let expected =
        [marks(1, AiMark::Nothing), marks(3, AiMark::Answer), marks(1, AiMark::Nothing), marks(2, AiMark::Answer)];
    assert_eq!(streamed.marks, expected.concat());
}

#[test]
fn a_stream_that_does_not_fit_is_a_mismatch() {
    let shapeless = json!([{"event": "message", "data": {}}]);
    assert_eq!(at(OpenaiResponses.stream(&messages(&shapeless)).unwrap_err()).0, "messages");
    let created = json!({"type": "response.created", "response": {"status": "in_progress"}});
    let error = json!({"type": "error", "code": "rate_limit_exceeded", "message": "Slow down"});
    let failed = json!([{"data": created}, {"data": error}]);
    let failed = at(OpenaiResponses.stream(&messages(&failed)).unwrap_err());
    assert_eq!(failed, ("messages[1].data".to_owned(), Some("Slow down".to_owned())));
    let ended = json!({"type": "response.failed", "response": {"status": "failed", "error": {"message": "Boom"}}});
    let ended = at(OpenaiResponses.stream(&messages(&json!([{"data": created}, {"data": ended}]))).unwrap_err());
    assert_eq!(ended, ("messages[1].data.response.error".to_owned(), Some("Boom".to_owned())));
    let piece = json!({"type": "response.function_call_arguments.delta", "delta": "{"});
    let unindexed = json!([{"data": created}, {"data": piece}]);
    assert_eq!(at(OpenaiResponses.stream(&messages(&unindexed)).unwrap_err()).0, "messages[1].data.output_index");
}

#[test]
fn a_whole_answer_carries_its_text_parts_logprobs() {
    let body = json(include_str!("../../tests/fixtures/ai/openai-responses-logprobs.json"));
    let answer = OpenaiResponses.whole(&body).unwrap();
    assert_eq!(answer.text, "Polite.\nVerdict: pass");
    let logprobs = answer.logprobs.unwrap();
    assert_eq!(logprobs.iter().map(|token| token.token.as_str()).collect::<String>(), answer.text);
    assert_eq!(logprobs.last().map(|token| token.top.len()), Some(2));
    let plain =
        OpenaiResponses.whole(&json(include_str!("../../tests/fixtures/ai/openai-responses-whole.json"))).unwrap();
    assert_eq!(plain.logprobs, None);
}
