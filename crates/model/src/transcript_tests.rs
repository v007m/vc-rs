use serde_json::{Number, json};

use super::{ToolRecord, Transcript, TranscriptTurn, UserLine, UserSpend};
use crate::{Stopped, ToolKind};

fn tool(id: &str, name: &str, error: Option<&str>) -> ToolRecord {
    ToolRecord {
        id: id.to_owned(),
        name: name.to_owned(),
        args: json!({"orderId": "4411"}),
        result: json!({"status": "processing"}),
        error: error.map(str::to_owned),
        kind: error.is_none().then_some(ToolKind::Result),
        exchange: None,
    }
}

fn turn(exchange: u32, text: &str, tools: Vec<ToolRecord>) -> TranscriptTurn {
    TranscriptTurn {
        exchange,
        text: text.to_owned(),
        finish_reason: Some(if tools.is_empty() { "stop" } else { "tool_calls" }.to_owned()),
        model: Some("gpt-4.1-mini".to_owned()),
        elapsed_ms: 800,
        first_token_ms: None,
        usage: json!({"inputTokens": 210, "outputTokens": 18}),
        cost: Number::from_f64(0.0004),
        tools,
        user: None,
    }
}

fn conversation() -> Transcript {
    let first =
        turn(0, "", vec![tool("call_1", "lookupOrder", None), tool("vc_1_2", "sendEmail", Some("unknown tool"))]);
    Transcript {
        stopped: Stopped::Answered,
        elapsed_ms: 2100,
        opening: Some("Where is order 4411?".to_owned()),
        turns: vec![first, turn(1, "Your order is on its way.", Vec::new())],
        usage: json!({"inputTokens": 420, "outputTokens": 36}),
        cost: Number::from_f64(0.0008),
        user: None,
    }
}

#[test]
fn the_ai_json_lists_every_call_with_its_turn_result_and_error() {
    let ai = conversation().to_ai_json();
    assert_eq!(ai["toolCalls"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        ai["toolCalls"][1],
        json!({"id": "vc_1_2", "name": "sendEmail", "args": {"orderId": "4411"}, "turn": 1,
               "result": {"status": "processing"}, "error": "unknown tool"})
    );
    assert_eq!(ai["loop"], json!({"stopped": "answered", "elapsed": 2100, "user": null}));
}

#[test]
fn each_turn_reads_as_an_unlooped_answer_with_its_timing() {
    let ai = conversation().to_ai_json();
    let second = &ai["turns"][1];
    assert_eq!(second["text"], "Your order is on its way.");
    assert_eq!(second["toolCalls"], json!([]));
    assert_eq!(second["timing"], json!({"total": 800, "firstToken": null}));
    assert_eq!(
        ai["turns"][0]["toolCalls"][0],
        json!({"id": "call_1", "name": "lookupOrder", "args": {"orderId": "4411"}})
    );
    assert_eq!(conversation().tool_calls(), 2);
}

#[test]
fn a_simulated_users_spend_is_reported_apart() {
    let mut transcript = conversation();
    let usage = json!({"inputTokens": 50, "outputTokens": 5});
    transcript.turns[1].user = Some(UserLine { text: "###STOP###".to_owned(), usage: usage.clone(), cost: None });
    transcript.user = Some(UserSpend { turns: 1, usage, cost: None });
    transcript.stopped = Stopped::User;
    let ai = transcript.to_ai_json();
    assert_eq!(ai["loop"]["user"], json!({"turns": 1, "usage": {"inputTokens": 50, "outputTokens": 5}, "cost": null}));
    assert_eq!(ai["turns"][1]["user"]["text"], "###STOP###");
    assert_eq!(ai["loop"]["stopped"], "user");
}

#[test]
fn without_texts_keeps_the_shape_and_the_numbers_but_no_words() {
    let mut transcript = conversation();
    transcript.turns[1].user = Some(UserLine { text: "thanks".to_owned(), usage: json!({}), cost: None });
    let kept = transcript.clone().without_texts();
    assert_eq!(kept.opening, None);
    assert_eq!(kept.turns[1].text, "");
    assert_eq!(kept.turns[1].user.as_ref().map(|user| user.text.as_str()), Some(""));
    let (looked, unknown) = (&kept.turns[0].tools[0], &kept.turns[0].tools[1]);
    assert_eq!((&looked.args, &looked.result, &looked.error), (&json!(null), &json!(null), &None));
    assert_eq!((unknown.name.as_str(), unknown.error.as_deref()), ("sendEmail", Some("")));
    assert_eq!(
        (kept.stopped, kept.elapsed_ms, &kept.usage, &kept.cost),
        (transcript.stopped, transcript.elapsed_ms, &transcript.usage, &transcript.cost)
    );
    assert_eq!(kept.turns[0].model, transcript.turns[0].model);
}
