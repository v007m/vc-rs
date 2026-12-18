use serde_json::{Value, json};
use vc_model::{AiFormatName, AiSpec};

use super::{OpenaiChatTurns, ToolReply, TurnReply, history, next_body, with_ids};
use crate::ai::{AiAnswer, AiFormats, AiToolCall};

fn call(id: Option<&str>, name: &str) -> AiToolCall {
    AiToolCall { id: id.map(str::to_owned), name: name.to_owned(), args: json!({}) }
}

#[test]
fn a_format_has_turns_exactly_where_the_model_says_it_converses() {
    let formats = AiFormats::standard();
    for name in AiFormatName::ALL {
        let format = formats.format(&AiSpec { format: name, price: None, paths: None, plugin: None }).unwrap();
        assert_eq!(format.turns().is_some(), name.converses(), "{}", name.key());
    }
}

#[test]
fn a_result_is_text_as_it_is_any_other_value_compact_json_and_an_error_an_error_object() {
    assert_eq!(ToolReply::new("c1", "lookup", json!("shipped")).text(), "shipped");
    assert_eq!(ToolReply::new("c1", "lookup", json!({"status": "shipped"})).text(), r#"{"status":"shipped"}"#);
    assert_eq!(ToolReply::new("c1", "lookup", json!(3)).text(), "3");
    assert_eq!(ToolReply::failed("c1", "lookup", "no such order").text(), r#"{"error":"no such order"}"#);
}

#[test]
fn a_call_the_provider_sent_no_id_for_gets_one_named_by_its_turn_and_place() {
    let answer = AiAnswer {
        tool_calls: vec![call(None, "a"), call(Some("call_b"), "b"), call(None, "c")],
        ..AiAnswer::default()
    };
    let ids: Vec<_> = with_ids(answer, 2).tool_calls.into_iter().map(|call| call.id).collect();
    assert_eq!(ids, [Some("vc_2_1".to_owned()), Some("call_b".to_owned()), Some("vc_2_3".to_owned())]);
}

#[test]
fn the_next_body_is_the_conversation_the_model_s_turn_and_the_reply_and_history_stops_before_the_reply() {
    let sent =
        json!({"model": "gpt-4o", "temperature": 0, "messages": [{"role": "user", "content": "Where is 4411?"}]});
    let message = json!({"role": "assistant", "content": null, "tool_calls": [
        {"id": "call_1", "type": "function", "function": {"name": "lookupOrder", "arguments": "{\"orderId\":\"4411\"}"}}
    ]});
    let answered = json!({"status": 200, "body": {"choices": [{"message": message}]}});
    let answer = AiAnswer { tool_calls: vec![call(Some("call_1"), "lookupOrder")], ..AiAnswer::default() };
    let results = [ToolReply::new("call_1", "lookupOrder", json!({"status": "shipped"}))];
    let next = next_body(&OpenaiChatTurns, (&sent, &answered, &answer), &TurnReply::Tools(&results)).unwrap();
    let reply = json!({"role": "tool", "tool_call_id": "call_1", "content": "{\"status\":\"shipped\"}"});
    let expected = json!({"model": "gpt-4o", "temperature": 0, "messages": [sent["messages"][0], message, reply]});
    assert_eq!(next, expected, "everything else in the body stays");
    let told = history(&OpenaiChatTurns, (&sent, &answered, &answer)).unwrap();
    assert_eq!(told, json!([sent["messages"][0], message]));
}

#[test]
fn a_body_without_its_conversation_is_a_mismatch_at_its_key() {
    let mismatch = next_body(
        &OpenaiChatTurns,
        (&json!({"prompt": "hi"}), &Value::Null, &AiAnswer::default()),
        &TurnReply::User("more"),
    );
    assert_eq!(mismatch.unwrap_err().path, "body.messages");
}
