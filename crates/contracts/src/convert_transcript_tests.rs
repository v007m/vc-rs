use serde_json::{Number, json};
use vc_model::{Stopped, ToolKind, ToolRecord, Transcript, TranscriptTurn, UserLine, UserSpend};

use crate::results::v1 as wire;

fn transcript() -> Transcript {
    let tool = ToolRecord {
        id: "call_1".to_owned(),
        name: "lookupOrder".to_owned(),
        args: json!({"orderId": "4411"}),
        result: json!("shipped"),
        error: None,
        kind: Some(ToolKind::Call),
        exchange: Some(1),
    };
    let turn = TranscriptTurn {
        exchange: 0,
        text: "Order 4411 shipped.".to_owned(),
        finish_reason: Some("stop".to_owned()),
        model: Some("gpt-4.1-mini".to_owned()),
        elapsed_ms: 812,
        first_token_ms: Some(90),
        usage: json!({"inputTokens": 210}),
        cost: Number::from_f64(0.0004),
        tools: vec![tool],
        user: Some(UserLine { text: "###STOP###".to_owned(), usage: json!({}), cost: None }),
    };
    Transcript {
        stopped: Stopped::Max,
        elapsed_ms: 2100,
        opening: Some("Where is order 4411?".to_owned()),
        turns: vec![turn],
        usage: json!({"inputTokens": 210}),
        cost: None,
        user: Some(UserSpend { turns: 1, usage: json!({}), cost: Number::from_f64(0.0001) }),
    }
}

#[test]
fn a_transcript_travels_with_its_words_json_text_and_absent_costs() {
    let wire = wire::Transcript::from(&transcript());
    assert_eq!((wire.stopped.as_str(), wire.elapsed_ms, wire.cost), ("max", 2100, None));
    assert_eq!(wire.opening.as_deref(), Some("Where is order 4411?"));
    assert_eq!(wire.usage, r#"{"inputTokens":210}"#);
    assert_eq!(wire.user.map(|user| (user.turns, user.cost)), Some((1, Some(0.0001))));
    let turn = &wire.turns[0];
    assert_eq!((turn.elapsed_ms, turn.first_token_ms, turn.cost), (812, Some(90), Some(0.0004)));
    assert_eq!(turn.user.as_ref().map(|user| user.text.as_str()), Some("###STOP###"));
    let tool = &turn.tools[0];
    assert_eq!((tool.args.as_str(), tool.result.as_str()), (r#"{"orderId":"4411"}"#, r#""shipped""#));
    assert_eq!((tool.kind.as_deref(), tool.exchange, &tool.error), (Some("call"), Some(1), &None));
}
