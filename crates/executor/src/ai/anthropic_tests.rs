use serde_json::json;

use super::super::fixtures::{at, json, marks, messages};
use super::super::{AiFormat, AiMark, AiUsage};
use super::Anthropic;

#[test]
fn a_whole_answer_joins_its_text_blocks_and_sums_the_input() {
    let answer = Anthropic.whole(&json(include_str!("../../tests/fixtures/ai/anthropic-whole.json"))).unwrap();
    assert_eq!(Anthropic.name(), "anthropic");
    assert_eq!(answer.text, "The capital is Paris.", "thinking is left out");
    assert_eq!(answer.finish_reason.as_deref(), Some("stop"), "`end_turn`");
    assert_eq!(answer.model.as_deref(), Some("claude-sonnet-4-5-20250929"));
    let usage = AiUsage {
        input_tokens: Some(12 + 1500 + 300),
        output_tokens: Some(41),
        cached_tokens: Some(1500),
        cache_write_tokens: Some(300),
        reasoning_tokens: None,
    };
    assert_eq!(answer.usage, usage);
}

#[test]
fn a_whole_tool_use_block_is_a_call() {
    let answer = Anthropic.whole(&json(include_str!("../../tests/fixtures/ai/anthropic-tool.json"))).unwrap();
    assert_eq!(
        (answer.text.as_str(), answer.finish_reason.as_deref()),
        ("Let me check the weather.", Some("tool_calls"))
    );
    let [call] = answer.tool_calls.as_slice() else { panic!("{:?}", answer.tool_calls) };
    assert_eq!((call.id.as_deref(), call.name.as_str()), (Some("toolu_01A09q90qw90lq917835lq9"), "weather"));
    assert_eq!(call.args, json!({"city": "Paris", "unit": "celsius"}));
    assert_eq!((answer.usage.input_tokens, answer.usage.cached_tokens), (Some(472), None), "no cache counts");
}

#[test]
fn a_whole_body_that_does_not_fit_is_a_mismatch() {
    let error = json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}});
    assert_eq!(at(Anthropic.whole(&error).unwrap_err()), ("body.error".to_owned(), Some("Overloaded".to_owned())));
    assert_eq!(at(Anthropic.whole(&json!({})).unwrap_err()).0, "body.content");
    let nameless = json!({"content": [{"type": "tool_use", "id": "toolu_1", "input": {}}]});
    assert_eq!(at(Anthropic.whole(&nameless).unwrap_err()).0, "body.content[0].name");
}

#[test]
fn a_stream_is_rebuilt_from_its_blocks_and_each_event_marked() {
    let stream = json(include_str!("../../tests/fixtures/ai/anthropic-stream.json"));
    let streamed = Anthropic.stream(&messages(&stream)).unwrap();
    let answer = &streamed.answer;
    assert_eq!((answer.text.as_str(), answer.finish_reason.as_deref()), ("Checking now.", Some("tool_calls")));
    let [call] = answer.tool_calls.as_slice() else { panic!("{:?}", answer.tool_calls) };
    assert_eq!((call.id.as_deref(), call.name.as_str()), (Some("toolu_01T1x1fJ34qAmk2tNTrN7Up6"), "weather"));
    assert_eq!(call.args, json!({"city": "Paris"}), "the pieces joined, then parsed");
    let usage = answer.usage;
    assert_eq!((usage.input_tokens, usage.output_tokens, usage.cached_tokens), (Some(125), Some(89), Some(100)));
    assert_eq!((usage.cache_write_tokens, usage.reasoning_tokens), (Some(0), None));
    let expected = [
        marks(3, AiMark::Nothing),
        marks(1, AiMark::Reasoning),
        marks(3, AiMark::Nothing),
        marks(2, AiMark::Answer),
        marks(1, AiMark::Nothing),
        marks(4, AiMark::Answer),
        marks(3, AiMark::Nothing),
    ];
    assert_eq!(streamed.marks, expected.concat(), "start, ping, signature and stops carry nothing");
}

#[test]
fn a_stream_that_does_not_fit_is_a_mismatch() {
    let start =
        json!({"type": "message_start", "message": {"model": "claude-haiku-4-5", "usage": {"input_tokens": 3}}});
    let error = json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}});
    let failed = json!([{"event": "message_start", "data": start}, {"event": "error", "data": error}]);
    let failed = at(Anthropic.stream(&messages(&failed)).unwrap_err());
    assert_eq!(failed, ("messages[1].data.error".to_owned(), Some("Overloaded".to_owned())));
    let shapeless = json!([{"event": "message", "data": {}}]);
    assert_eq!(at(Anthropic.stream(&messages(&shapeless)).unwrap_err()).0, "messages");
    let piece = json!({"type": "content_block_delta", "delta": {"type": "input_json_delta", "partial_json": "{"}});
    let unindexed = json!([{"data": start}, {"data": piece}]);
    assert_eq!(at(Anthropic.stream(&messages(&unindexed)).unwrap_err()).0, "messages[1].data.index");
}
