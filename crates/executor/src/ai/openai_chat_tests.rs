use serde_json::json;

use super::super::fixtures::{at, json, marks, messages};
use super::super::{AiFormat, AiMark, AiUsage};
use super::OpenaiChat;

#[test]
fn a_whole_answer_leaves_the_reasoning_out_and_reads_the_usage() {
    let answer = OpenaiChat.whole(&json(include_str!("../../tests/fixtures/ai/openai-chat-whole.json"))).unwrap();
    assert_eq!(OpenaiChat.name(), "openai-chat");
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("Paris.", Some("stop")));
    assert_eq!(answer.model.as_deref(), Some("o3-mini-2025-01-31"));
    let usage = AiUsage {
        input_tokens: Some(1117),
        output_tokens: Some(46),
        cached_tokens: Some(1024),
        cache_write_tokens: None,
        reasoning_tokens: Some(32),
    };
    assert_eq!(answer.usage, usage);
    assert!(answer.tool_calls.is_empty() && answer.contexts.is_empty());
}

#[test]
fn whole_tool_calls_parse_their_arguments_or_keep_the_text() {
    let answer = OpenaiChat.whole(&json(include_str!("../../tests/fixtures/ai/openai-chat-tools.json"))).unwrap();
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("", Some("tool_calls")));
    let calls: Vec<_> =
        answer.tool_calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (weather, empty, shell) = (json!({"city": "Paris"}), json!({}), json!("ls -la"));
    let expected = [
        (Some("call_weather"), "weather", &weather),
        (Some("call_clock"), "clock", &empty),
        (Some("call_shell"), "shell", &shell),
    ];
    assert_eq!(calls, expected);
    assert_eq!((answer.usage.input_tokens, answer.usage.cached_tokens), (Some(82), None));
}

#[test]
fn a_whole_body_that_does_not_fit_is_a_mismatch() {
    let empty = OpenaiChat.whole(&json!({})).unwrap_err();
    assert_eq!(at(empty), ("body.choices[0].message".to_owned(), None));
    let error = json!({"error": {"message": "Incorrect API key provided", "type": "invalid_request_error"}});
    let refused = OpenaiChat.whole(&error).unwrap_err();
    assert_eq!(at(refused), ("body.error".to_owned(), Some("Incorrect API key provided".to_owned())));
    let nameless = json!({"choices": [{"message": {"tool_calls": [{"function": {"arguments": "{}"}}]}}]});
    let path = at(OpenaiChat.whole(&nameless).unwrap_err()).0;
    assert_eq!(path, "body.choices[0].message.tool_calls[0].function.name");
}

#[test]
fn a_stream_is_rebuilt_and_each_chunk_marked() {
    let stream = json(include_str!("../../tests/fixtures/ai/openai-chat-stream.json"));
    let streamed = OpenaiChat.stream(&messages(&stream)).unwrap();
    let answer = &streamed.answer;
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("echo: hello", Some("stop")));
    assert_eq!(answer.model.as_deref(), Some("o3-mini-2025-01-31"), "the last chunk's model");
    let usage = answer.usage;
    assert_eq!((usage.input_tokens, usage.output_tokens, usage.cached_tokens), (Some(5), Some(4), Some(2)));
    assert_eq!((usage.cache_write_tokens, usage.reasoning_tokens), (None, Some(2)));
    let mut expected = marks(1, AiMark::Nothing);
    expected.extend(marks(2, AiMark::Reasoning).into_iter().chain(marks(2, AiMark::Answer)));
    expected.extend(marks(4, AiMark::Nothing));
    assert_eq!(streamed.marks, expected, "the role chunk, data that is not JSON, the usage and `[DONE]` carry nothing");
}

#[test]
fn streamed_tool_calls_are_merged_by_index_and_a_cut_off_stream_has_no_usage() {
    let stream = json(include_str!("../../tests/fixtures/ai/openai-chat-stream-tools.json"));
    let streamed = OpenaiChat.stream(&messages(&stream)).unwrap();
    let calls = &streamed.answer.tool_calls;
    let read: Vec<_> = calls.iter().map(|call| (call.id.as_deref(), call.name.as_str(), &call.args)).collect();
    let (city, zone) = (json!({"city": "Paris"}), json!({"tz": "UTC"}));
    assert_eq!(read, [(Some("call_a"), "weather", &city), (Some("call_b"), "clock", &zone)]);
    assert_eq!(streamed.answer.finish_reason.as_deref(), Some("tool_calls"));
    assert_eq!(streamed.answer.usage, AiUsage::default(), "no usage chunk came");
    assert_eq!(streamed.marks, [marks(4, AiMark::Answer), marks(1, AiMark::Nothing)].concat());
}

#[test]
fn a_stream_that_does_not_fit_is_a_mismatch() {
    let shapeless = json!([{"event": "message", "data": {}}, {"event": "message", "data": "[DONE]"}]);
    assert_eq!(at(OpenaiChat.stream(&messages(&shapeless)).unwrap_err()).0, "messages");
    let failed = json!([{"data": {"choices": []}}, {"data": {"error": {"message": "overloaded"}}}]);
    let failed = at(OpenaiChat.stream(&messages(&failed)).unwrap_err());
    assert_eq!(failed, ("messages[1].data.error".to_owned(), Some("overloaded".to_owned())));
    let odd = json!([{"data": {"choices": {"0": {}}}}]);
    assert_eq!(at(OpenaiChat.stream(&messages(&odd)).unwrap_err()).0, "messages[0].data.choices");
}

#[test]
fn a_whole_answer_carries_its_logprobs_when_sent_and_none_otherwise() {
    let answer = OpenaiChat.whole(&json(include_str!("../../tests/fixtures/ai/openai-chat-logprobs.json"))).unwrap();
    let logprobs = answer.logprobs.unwrap();
    assert_eq!(logprobs.len(), 7);
    let last = logprobs.last().unwrap();
    assert_eq!((last.token.as_str(), last.top.len()), (" 4", 3));
    let plain = OpenaiChat.whole(&json(include_str!("../../tests/fixtures/ai/openai-chat-whole.json"))).unwrap();
    assert_eq!(plain.logprobs, None);
    assert!(!plain.to_json().as_object().unwrap().contains_key("logprobs"), "`response.ai` does not show them");
}
