use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use serde_json::json;
use vc_engine::Transcript;

use super::{CLOSED_CHARS, conversation_lines};
use crate::run_model::ConversationLine;
use crate::theme;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

/// One turn calling `findOrder`, whose result is long, then `max` with the model still calling.
fn stopped_at_max() -> ConversationLine {
    let order = json!({"orderId": "4411", "note": "x".repeat(90), "status": "processing"});
    let call = |id: &str| {
        json!({"id": id, "name": "findOrder", "args": {"orderId": "4411"}, "result": order, "error": null,
               "kind": "call", "exchange": 1})
    };
    let turn = |text: &str, tools: serde_json::Value| {
        json!({"exchange": 0, "text": text, "finishReason": "tool_calls", "model": "m", "elapsedMs": 640,
               "firstTokenMs": null, "usage": {}, "cost": null, "tools": tools, "user": null})
    };
    let transcript: Transcript = serde_json::from_value(json!({
        "stopped": "max", "elapsedMs": 1300, "opening": "Cancel 4411\u{1b}[2J please",
        "turns": [turn("", json!([call("a")])), turn("checking again", json!([call("b")]))],
        "usage": {}, "cost": null, "user": null,
    }))
    .unwrap();
    ConversationLine { action: "chat".to_owned(), transcript }
}

#[test]
fn the_stop_word_is_coloured_and_a_tool_row_is_one_line_until_opened() {
    let conversation = stopped_at_max();
    let closed = conversation_lines(&conversation, false);
    assert_eq!(text(&closed[0]), "Conversation · chat");
    assert_eq!(text(&closed[1]), "2 turns · 2 tool calls (findOrder) · max · 1.3s");
    assert_eq!(closed[1].spans[1].style, theme::FAIL, "max fails");
    assert_eq!(text(&closed[2]), "    user       Cancel 4411\u{fffd}[2J please  ", "control characters are cleaned");
    let tool = text(&closed[4]);
    assert!(tool.contains('…') && tool.contains("  call"), "{tool}");
    let opened = conversation_lines(&conversation, true);
    assert!(text(&opened[4]).contains("\"status\":\"processing\""), "opened whole");
    assert!(text(&opened[4]).chars().count() > CLOSED_CHARS + 20);
}

#[test]
fn draws_the_conversation_in_the_detail_pane() {
    let mut terminal = Terminal::new(TestBackend::new(96, 8)).unwrap();
    let lines = conversation_lines(&stopped_at_max(), false);
    terminal.draw(|frame| frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), frame.area())).unwrap();
    insta::assert_snapshot!("conversation_closed", terminal.backend());
}
