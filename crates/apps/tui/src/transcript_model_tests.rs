use serde_json::json;
use vc_engine::{Speaker, Transcript};

use super::{TranscriptCursor, rows_with_tools};

/// An opening, then two turns: one calling `a` and `b`, one calling `c`.
fn transcript() -> Transcript {
    let call = |name: &str| json!({"id": name, "name": name, "args": {}, "result": name, "error": null, "kind": null, "exchange": null});
    let turn = |tools: serde_json::Value| {
        json!({"exchange": 0, "text": "", "finishReason": null, "model": null, "elapsedMs": 1, "firstTokenMs": null,
               "usage": {}, "cost": null, "tools": tools, "user": null})
    };
    serde_json::from_value(json!({
        "stopped": "answered", "elapsedMs": 2, "opening": "hi",
        "turns": [turn(json!([call("a"), call("b")])), turn(json!([call("c")]))],
        "usage": {}, "cost": null, "user": null,
    }))
    .unwrap()
}

#[test]
fn each_tool_row_carries_its_own_call_in_order() {
    let transcript = transcript();
    let rows = rows_with_tools(&transcript);
    let tools: Vec<Option<&str>> = rows.iter().map(|(_, tool)| tool.map(|tool| tool.name.as_str())).collect();
    assert_eq!(tools, [None, None, Some("a"), Some("b"), None, Some("c")]);
    assert!(rows.iter().all(|(row, tool)| (row.speaker == Speaker::Tool) == tool.is_some()));
}

#[test]
fn the_cursor_steps_and_pages_within_the_rows_and_toggles_the_chosen_row() {
    let mut cursor = TranscriptCursor::new(1);
    cursor.step(6, (true, false));
    assert_eq!((cursor.conversation, cursor.row), (1, 1));
    cursor.step(6, (true, true));
    assert_eq!(cursor.row, 5, "a page stops at the last row");
    cursor.step(6, (false, true));
    assert_eq!(cursor.row, 0);
    cursor.toggle();
    assert!(cursor.open.contains(&0));
    cursor.toggle();
    assert!(cursor.open.is_empty());
}
