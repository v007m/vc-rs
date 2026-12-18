use serde_json::{Value, json};

use super::super::{AiTurns, ToolReply, TurnReply, with_ids};
use super::OpenaiChatTurns;
use crate::ai::AiFormat;
use crate::ai::fixtures::{json, messages};
use crate::ai::openai_chat::OpenaiChat;

fn whole_root(body: &Value) -> Value {
    json!({"status": 200, "body": body})
}

#[test]
fn a_whole_turn_is_the_message_s_content_and_calls_verbatim() {
    let body = json(include_str!("../../../tests/fixtures/ai/openai-chat-tools.json"));
    let answer = with_ids(OpenaiChat.whole(&body).unwrap(), 1);
    let turn = OpenaiChatTurns.assistant(&whole_root(&body), &answer).unwrap();
    let calls = &body["choices"][0]["message"]["tool_calls"];
    assert_eq!(turn, [json!({"role": "assistant", "content": null, "tool_calls": calls})]);
    let text = json(include_str!("../../../tests/fixtures/ai/openai-chat-whole.json"));
    let answer = OpenaiChat.whole(&text).unwrap();
    let turn = OpenaiChatTurns.assistant(&whole_root(&text), &answer).unwrap();
    assert_eq!(turn, [json!({"role": "assistant", "content": "Paris."})], "reasoning and refusal are left out");
}

#[test]
fn a_streamed_turn_is_rebuilt_with_each_call_s_arguments_as_compact_json() {
    let stream = json(include_str!("../../../tests/fixtures/ai/openai-chat-stream-tools.json"));
    let answer = with_ids(OpenaiChat.stream(&messages(&stream)).unwrap().answer, 1);
    let turn = OpenaiChatTurns.assistant(&json!({"status": 200, "messages": stream}), &answer).unwrap();
    let golden = json!({"role": "assistant", "content": null, "tool_calls": [
        {"id": "call_a", "type": "function", "function": {"name": "weather", "arguments": "{\"city\":\"Paris\"}"}},
        {"id": "call_b", "type": "function", "function": {"name": "clock", "arguments": "{\"tz\":\"UTC\"}"}},
    ]});
    assert_eq!(turn, [golden]);
    let text = json(include_str!("../../../tests/fixtures/ai/openai-chat-stream.json"));
    let answer = OpenaiChat.stream(&messages(&text)).unwrap().answer;
    let turn = OpenaiChatTurns.assistant(&json!({"messages": text}), &answer).unwrap();
    assert_eq!(turn, [json!({"role": "assistant", "content": "echo: hello"})]);
}

#[test]
fn a_call_without_an_id_gets_the_one_its_result_names() {
    let body = json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [
        {"type": "function", "function": {"name": "clock", "arguments": "{}"}}
    ]}}]});
    let answer = with_ids(OpenaiChat.whole(&body).unwrap(), 3);
    let turn = OpenaiChatTurns.assistant(&whole_root(&body), &answer).unwrap();
    assert_eq!(turn[0]["tool_calls"][0]["id"], "vc_3_1");
}

#[test]
fn each_result_is_a_tool_message_in_call_order_and_a_user_line_a_user_message() {
    let results = [ToolReply::new("call_a", "weather", json!({"c": 21})), ToolReply::failed("call_b", "clock", "down")];
    let golden = [
        json!({"role": "tool", "tool_call_id": "call_a", "content": "{\"c\":21}"}),
        json!({"role": "tool", "tool_call_id": "call_b", "content": "{\"error\":\"down\"}"}),
    ];
    assert_eq!(OpenaiChatTurns.reply(&TurnReply::Tools(&results)), golden);
    assert_eq!(OpenaiChatTurns.reply(&TurnReply::User("thanks")), [json!({"role": "user", "content": "thanks"})]);
}

#[test]
fn the_opening_is_the_last_user_text() {
    let sent = json!({"messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "Hi"},
        {"role": "assistant", "content": "Hello"},
        {"role": "user", "content": [{"type": "text", "text": "Where is "}, {"type": "text", "text": "4411?"}]},
    ]});
    assert_eq!(OpenaiChatTurns.opening(&sent).as_deref(), Some("Where is 4411?"));
    assert_eq!(OpenaiChatTurns.opening(&json!({"messages": []})), None);
    let mismatch = OpenaiChatTurns.assistant(&whole_root(&json!({"choices": []})), &crate::ai::AiAnswer::default());
    assert_eq!(mismatch.unwrap_err().path, "body.choices[0].message");
}
