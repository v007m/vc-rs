use serde_json::json;

use super::super::{AiTurns, ToolReply, TurnReply, with_ids};
use super::OpenaiResponsesTurns;
use crate::ai::fixtures::json;
use crate::ai::openai_responses::OpenaiResponses;
use crate::ai::{AiAnswer, AiFormat};

#[test]
fn a_text_input_is_one_user_message_and_a_list_is_kept() {
    let turns = OpenaiResponsesTurns;
    assert_eq!(turns.conversation(&json!({"input": "Hi"})).unwrap(), [json!({"role": "user", "content": "Hi"})]);
    let items = json!([{"role": "user", "content": [{"type": "input_text", "text": "Hi"}]}]);
    assert_eq!(turns.conversation(&json!({"input": items})).unwrap(), items.as_array().unwrap().clone());
    assert_eq!(turns.conversation(&json!({"input": 3})).unwrap_err().path, "body.input");
    assert_eq!(turns.opening(&json!({"input": items})).as_deref(), Some("Hi"));
    assert_eq!(turns.opening(&json!({"input": "Hello"})).as_deref(), Some("Hello"));
}

#[test]
fn a_whole_turn_is_every_output_item_verbatim() {
    let body = json(include_str!("../../../tests/fixtures/ai/openai-responses-tools.json"));
    let answer = with_ids(OpenaiResponses.whole(&body).unwrap(), 1);
    let turn = OpenaiResponsesTurns.assistant(&json!({"body": body}), &answer).unwrap();
    assert_eq!(turn, body["output"].as_array().unwrap().clone());
}

#[test]
fn a_streamed_turn_is_the_output_of_the_event_that_ended_it() {
    let output = json!([
        {"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "gAAA"},
        {"type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "lookupOrder", "arguments": "{\"orderId\":\"4411\"}"},
    ]);
    let stream = json!([
        {"event": "response.created", "data": {"type": "response.created", "response": {"output": []}}},
        {"event": "response.completed", "data": {"type": "response.completed", "response": {"output": output}}},
    ]);
    let turn = OpenaiResponsesTurns.assistant(&json!({"messages": stream}), &AiAnswer::default()).unwrap();
    assert_eq!(turn, output.as_array().unwrap().clone(), "reasoning items go back as OpenAI asks");
    let cut = json!({"messages": [stream[0]]});
    assert_eq!(OpenaiResponsesTurns.assistant(&cut, &AiAnswer::default()).unwrap_err().path, "messages");
}

#[test]
fn each_result_is_a_function_call_output_item() {
    let results = [ToolReply::new("call_1", "lookupOrder", json!({"status": "shipped"}))];
    let golden = json!({"type": "function_call_output", "call_id": "call_1", "output": "{\"status\":\"shipped\"}"});
    assert_eq!(OpenaiResponsesTurns.reply(&TurnReply::Tools(&results)), [golden]);
    assert_eq!(OpenaiResponsesTurns.reply(&TurnReply::User("ok")), [json!({"role": "user", "content": "ok"})]);
}
