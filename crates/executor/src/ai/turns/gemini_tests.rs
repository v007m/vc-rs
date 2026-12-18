use serde_json::json;

use super::super::{AiTurns, ToolReply, TurnReply, with_ids};
use super::GeminiTurns;
use crate::ai::fixtures::{json, messages};
use crate::ai::gemini::Gemini;
use crate::ai::{AiAnswer, AiFormat};

#[test]
fn a_whole_turn_is_the_candidate_s_parts_verbatim_each_call_with_an_id() {
    let body = json(include_str!("../../../tests/fixtures/ai/gemini-tools.json"));
    let answer = with_ids(Gemini.whole(&body).unwrap(), 1);
    let turn = GeminiTurns.assistant(&json!({"body": body}), &answer).unwrap();
    let golden = json!({"role": "model", "parts": [
        {"functionCall": {"name": "weather", "args": {"city": "Paris"}, "id": "vc_1_1"}},
        {"functionCall": {"id": "fc-clock", "name": "clock"}},
    ]});
    assert_eq!(turn, [golden]);
    let signed =
        json!({"candidates": [{"content": {"role": "model", "parts": [{"text": "Hi", "thoughtSignature": "c2ln"}]}}]});
    let turn = GeminiTurns.assistant(&json!({"body": signed}), &AiAnswer::default()).unwrap();
    assert_eq!(turn[0]["parts"], json!([{"text": "Hi", "thoughtSignature": "c2ln"}]), "the signature is kept");
}

#[test]
fn a_streamed_turn_is_every_chunk_s_parts_in_order_without_an_empty_text() {
    let stream = json(include_str!("../../../tests/fixtures/ai/gemini-stream.json"));
    let answer = Gemini.stream(&messages(&stream)).unwrap().answer;
    let turn = GeminiTurns.assistant(&json!({"messages": stream}), &answer).unwrap();
    let golden = json!({"role": "model", "parts": [
        {"text": "Thinking it over.", "thought": true},
        {"text": "echo:"},
        {"text": " hello"},
    ]});
    assert_eq!(turn, [golden]);
    let empty = GeminiTurns.assistant(&json!({"body": {"candidates": []}}), &AiAnswer::default());
    assert_eq!(empty.unwrap_err().path, "body.candidates[0].content.parts");
}

#[test]
fn the_results_are_one_user_content_of_function_responses_each_an_object() {
    let results = [
        ToolReply::new("vc_1_1", "weather", json!({"c": 21})),
        ToolReply::new("fc-clock", "clock", json!("12:00")),
        ToolReply::failed("fc-3", "lookup", "no such order"),
    ];
    let golden = json!({"role": "user", "parts": [
        {"functionResponse": {"name": "weather", "id": "vc_1_1", "response": {"c": 21}}},
        {"functionResponse": {"name": "clock", "id": "fc-clock", "response": {"result": "12:00"}}},
        {"functionResponse": {"name": "lookup", "id": "fc-3", "response": {"error": "no such order"}}},
    ]});
    assert_eq!(GeminiTurns.reply(&TurnReply::Tools(&results)), [golden]);
    assert_eq!(GeminiTurns.reply(&TurnReply::User("ok")), [json!({"role": "user", "parts": [{"text": "ok"}]})]);
}

#[test]
fn the_conversation_is_contents_and_the_opening_its_last_user_text() {
    let sent = json!({"systemInstruction": {"parts": [{"text": "Be brief."}]}, "contents": [
        {"role": "user", "parts": [{"text": "Weather in Paris?"}]},
        {"role": "user", "parts": [{"functionResponse": {"name": "weather", "response": {}}}]},
    ]});
    assert_eq!(GeminiTurns.conversation(&sent).unwrap().len(), 2);
    assert_eq!(GeminiTurns.opening(&sent).as_deref(), Some("Weather in Paris?"));
    let next = GeminiTurns.with_conversation(&sent, Vec::new());
    assert_eq!(next["systemInstruction"], sent["systemInstruction"]);
}
