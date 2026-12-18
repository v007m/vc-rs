use serde_json::json;

use super::{MAX_BYTES, MAX_ROW_CHARS, MAX_ROWS, text};
use vc_model::{AiFormatName, AiSpec};

use crate::ai::AiFormats;

#[test]
fn a_text_is_read_as_it_is_and_a_list_through_the_format_or_as_role_and_content() {
    let spec = AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None };
    let chat = AiFormats::standard().format(&spec).unwrap();
    assert_eq!(text(&json!("user: hi\nassistant: hello"), None).unwrap(), "user: hi\nassistant: hello");
    let messages = json!([
        {"role": "system", "content": "You are the Acme help desk."},
        {"role": "user", "content": "Where is order 4411?"},
        {"role": "assistant", "content": null, "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "lookupOrder", "arguments": "{\"orderId\":\"4411\"}"}}]},
        {"role": "tool", "tool_call_id": "c1", "content": "{\"status\":\"shipped\"}"},
        {"role": "assistant", "content": "It shipped yesterday."}
    ]);
    assert_eq!(
        text(&messages, chat.turns()).unwrap(),
        "user: Where is order 4411?\nassistant → lookupOrder {\"orderId\":\"4411\"}\ntool lookupOrder: {\"status\":\"shipped\"}\nassistant: It shipped yesterday."
    );
    assert_eq!(text(&messages, None).unwrap(), "user: Where is order 4411?\nassistant: It shipped yesterday.");
}

#[test]
fn a_value_that_is_no_conversation_is_an_error() {
    assert_eq!(text(&json!(3), None).unwrap_err(), "`conversation` is not a list of messages or a text");
    assert_eq!(
        text(&json!([{"role": "system", "content": "x"}]), None).unwrap_err(),
        "`conversation` holds no message a judge can read"
    );
}

#[test]
fn the_latest_rows_are_kept_each_cut_and_all_within_the_byte_limit() {
    let many: Vec<_> = (0..250).map(|n| json!({"role": "user", "content": format!("line {n}")})).collect();
    let kept = text(&json!(many), None).unwrap();
    let rows: Vec<&str> = kept.lines().collect();
    assert_eq!(
        (rows.len(), rows[0], rows[1], rows[200]),
        (MAX_ROWS + 1, "… 50 earlier rows", "user: line 50", "user: line 249")
    );
    let long = json!([{"role": "user", "content": "x".repeat(MAX_ROW_CHARS * 2)}]);
    let cut = text(&long, None).unwrap();
    assert_eq!(cut.chars().count(), "user: ".len() + MAX_ROW_CHARS - "user: ".len() + 1, "cut to the limit, then `…`");
    assert!(cut.ends_with('…'));
    let wide: Vec<_> =
        (0..100).map(|n| json!({"role": "user", "content": format!("{n} {}", "y".repeat(1500))})).collect();
    let kept = text(&json!(wide), None).unwrap();
    assert!(kept.len() <= MAX_BYTES + 40, "{}", kept.len());
    assert!(kept.starts_with("… ") && kept.ends_with(&"y".repeat(10)), "the earliest rows are left out");
}
