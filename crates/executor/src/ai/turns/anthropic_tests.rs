use serde_json::json;

use super::super::{AiTurns, ToolReply, TurnReply, with_ids};
use super::AnthropicTurns;
use crate::ai::anthropic::Anthropic;
use crate::ai::fixtures::{json, messages};
use crate::ai::{AiAnswer, AiFormat};

#[test]
fn a_whole_turn_is_the_content_blocks_verbatim() {
    let body = json(include_str!("../../../tests/fixtures/ai/anthropic-tool.json"));
    let answer = with_ids(Anthropic.whole(&body).unwrap(), 1);
    let turn = AnthropicTurns.assistant(&json!({"body": body}), &answer).unwrap();
    assert_eq!(turn, [json!({"role": "assistant", "content": body["content"]})]);
}

#[test]
fn a_streamed_turn_is_rebuilt_block_by_block_keeping_thinking_and_its_signature() {
    let stream = json(include_str!("../../../tests/fixtures/ai/anthropic-stream.json"));
    let answer = with_ids(Anthropic.stream(&messages(&stream)).unwrap().answer, 1);
    let turn = AnthropicTurns.assistant(&json!({"messages": stream}), &answer).unwrap();
    let golden = json!({"role": "assistant", "content": [
        {"type": "thinking", "thinking": "Weather needs a tool.", "signature": "EqQBCgIYAhIM"},
        {"type": "text", "text": "Checking now."},
        {"type": "tool_use", "id": "toolu_01T1x1fJ34qAmk2tNTrN7Up6", "name": "weather", "input": {"city": "Paris"}},
    ]});
    assert_eq!(turn, [golden]);
}

#[test]
fn a_stream_with_no_block_is_a_mismatch() {
    let stream = json!([{"data": {"type": "message_start", "message": {}}}]);
    let mismatch = AnthropicTurns.assistant(&json!({"messages": stream}), &AiAnswer::default());
    assert_eq!(mismatch.unwrap_err().path, "body.content");
}

#[test]
fn the_results_are_one_user_message_of_tool_result_blocks_an_error_marked() {
    let results = [ToolReply::new("toolu_1", "weather", json!("21C")), ToolReply::failed("toolu_2", "clock", "down")];
    let golden = json!({"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "toolu_1", "content": "21C"},
        {"type": "tool_result", "tool_use_id": "toolu_2", "content": "{\"error\":\"down\"}", "is_error": true},
    ]});
    assert_eq!(AnthropicTurns.reply(&TurnReply::Tools(&results)), [golden]);
    assert_eq!(AnthropicTurns.reply(&TurnReply::User("ok")), [json!({"role": "user", "content": "ok"})]);
}

#[test]
fn the_opening_skips_a_message_of_tool_results() {
    let sent = json!({"system": "Be brief.", "messages": [
        {"role": "user", "content": [{"type": "text", "text": "Weather in Paris?"}]},
        {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_1", "name": "weather", "input": {}}]},
        {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "toolu_1", "content": "21C"}]},
    ]});
    assert_eq!(AnthropicTurns.opening(&sent).as_deref(), Some("Weather in Paris?"));
    let next = AnthropicTurns.with_conversation(&sent, Vec::new());
    assert_eq!(next, json!({"system": "Be brief.", "messages": []}), "`system` stays in the body");
}
