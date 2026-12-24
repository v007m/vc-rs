use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use serde_json::json;
use vc_engine::Transcript;

use super::{CLOSED_CHARS, conversation_lines, transcript_pane};
use crate::run_model::ConversationLine;
use crate::theme;
use crate::transcript_model::TranscriptCursor;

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
fn the_stop_word_is_coloured_and_a_tool_row_is_one_line_in_the_test_view() {
    let closed = conversation_lines(&stopped_at_max());
    assert_eq!(text(&closed[0]), "Conversation · chat");
    assert_eq!(text(&closed[1]), "2 turns · 2 tool calls (findOrder) · max · 1.3s");
    assert_eq!(closed[1].spans[1].style, theme::FAIL, "max fails");
    assert_eq!(text(&closed[2]), "    user       Cancel 4411\u{fffd}[2J please  ", "control characters are cleaned");
    let tool = text(&closed[4]);
    assert!(tool.contains('…') && tool.contains("  call") && tool.chars().count() < CLOSED_CHARS + 30, "{tool}");
}

#[test]
fn an_open_tool_row_shows_its_arguments_and_result_as_pretty_json() {
    let conversation = stopped_at_max();
    let mut cursor = TranscriptCursor::new(0);
    cursor.row = 2;
    cursor.toggle();
    let (pane, chosen) = transcript_pane(&conversation, &cursor);
    let mut terminal = Terminal::new(TestBackend::new(96, 20)).unwrap();
    terminal.draw(|frame| frame.render_widget(pane, frame.area())).unwrap();
    insta::assert_snapshot!("transcript_open", terminal.backend());
    assert_eq!(chosen, 4, "the loop line, a blank, two rows, then the chosen tool row");
}

#[test]
fn draws_the_conversation_in_the_detail_pane() {
    let mut terminal = Terminal::new(TestBackend::new(96, 8)).unwrap();
    let lines = conversation_lines(&stopped_at_max());
    terminal.draw(|frame| frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), frame.area())).unwrap();
    insta::assert_snapshot!("conversation_closed", terminal.backend());
}

#[test]
fn an_open_tool_row_that_failed_shows_its_error_and_no_result() {
    let mut conversation = stopped_at_max();
    conversation.transcript.turns[0].tools[0].error = Some("no such order\u{7}".to_owned());
    let mut cursor = TranscriptCursor::new(0);
    cursor.row = 2;
    cursor.toggle();
    let (pane, _) = transcript_pane(&conversation, &cursor);
    let mut terminal = Terminal::new(TestBackend::new(96, 20)).unwrap();
    terminal.draw(|frame| frame.render_widget(pane, frame.area())).unwrap();
    let shown = format!("{}", terminal.backend());
    assert!(shown.contains("      error no such order·"), "the error, its bell cleaned:\n{shown}");
    assert!(!shown.contains("      result"), "{shown}");
}
