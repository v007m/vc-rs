use serde_json::json;
use vc_model::{
    Config, Event, OwnerKey, RedactRule, Stopped, ToolKind, ToolRecord, Transcript, TranscriptTurn, UserLine,
};

use crate::{MASKED, Redactor};

/// Hides `s3cr3t-key`, the `cardNumber` field and, by rule, anything shaped like `123-45-6789`.
fn configured() -> Redactor {
    let config = Config {
        redact_rules: vec![RedactRule::Regex(r"\d{3}-\d{2}-\d{4}".to_owned())],
        redact_fields: vec!["cardNumber".to_owned()],
        ..Config::default()
    };
    let redactor = Redactor::for_config(&config);
    redactor.hide_values(["s3cr3t-key"]);
    redactor
}

/// A conversation whose opening, answer, tool arguments, result, error and user line each hold
/// something to hide.
fn leaky() -> Transcript {
    let tool = ToolRecord {
        id: "call_1".to_owned(),
        name: "lookupOrder".to_owned(),
        args: json!({"key": "s3cr3t-key", "orderId": "4411"}),
        result: json!({"cardNumber": "4111111111111111", "ssn": "123-45-6789", "status": "processing"}),
        error: Some("rejected s3cr3t-key".to_owned()),
        kind: Some(ToolKind::Result),
        exchange: None,
    };
    let user = UserLine { text: "my key is s3cr3t-key".to_owned(), usage: json!({}), cost: None };
    let turn = TranscriptTurn {
        exchange: 0,
        text: "Your ssn is 123-45-6789".to_owned(),
        finish_reason: None,
        model: None,
        elapsed_ms: 1,
        first_token_ms: None,
        usage: json!({}),
        cost: None,
        tools: vec![tool],
        user: Some(user),
    };
    Transcript {
        stopped: Stopped::Answered,
        elapsed_ms: 1,
        opening: Some("use s3cr3t-key".to_owned()),
        turns: vec![turn],
        usage: json!({}),
        cost: None,
        user: None,
    }
}

async fn masked(transcript: Transcript) -> Transcript {
    let action = vc_model::ActionId::new(0);
    let event = Event::Conversed { action, owner: OwnerKey::Run, transcript: Box::new(transcript) };
    let Event::Conversed { transcript, .. } = configured().event(event).await else {
        unreachable!("the event keeps its kind")
    };
    *transcript
}

#[tokio::test]
async fn a_conversation_event_masks_texts_arguments_results_and_errors() {
    let transcript = masked(leaky()).await;
    assert_eq!(transcript.opening.as_deref(), Some(format!("use {MASKED}").as_str()));
    let turn = &transcript.turns[0];
    assert!(!turn.text.contains("123-45-6789"), "the rules run on the texts: {}", turn.text);
    let tool = &turn.tools[0];
    assert_eq!(tool.args, json!({"key": MASKED, "orderId": "4411"}));
    assert_eq!(tool.result["cardNumber"], MASKED);
    assert_ne!(tool.result["ssn"], "123-45-6789");
    assert_eq!(tool.result["status"], "processing");
    assert_eq!(tool.error.as_deref(), Some(format!("rejected {MASKED}").as_str()));
    assert_eq!(turn.user.as_ref().map(|user| user.text.as_str()), Some(format!("my key is {MASKED}").as_str()));
}

#[tokio::test]
async fn names_and_the_stop_word_stay() {
    let transcript = masked(leaky()).await;
    assert_eq!((transcript.stopped, transcript.turns[0].tools[0].name.as_str()), (Stopped::Answered, "lookupOrder"));
}

#[tokio::test]
async fn a_tool_name_model_or_finish_reason_the_model_made_a_secret_is_masked_too() {
    let mut leaky = leaky();
    let turn = &mut leaky.turns[0];
    (turn.model, turn.finish_reason) = (Some("m-s3cr3t-key".to_owned()), Some("s3cr3t-key".to_owned()));
    turn.tools[0].name = "s3cr3t-key".to_owned();
    let transcript = masked(leaky).await;
    let turn = &transcript.turns[0];
    assert_eq!(turn.tools[0].name, MASKED);
    assert_eq!(
        (turn.model.as_deref(), turn.finish_reason.as_deref()),
        (Some(format!("m-{MASKED}").as_str()), Some(MASKED))
    );
}
