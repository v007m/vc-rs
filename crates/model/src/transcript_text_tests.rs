use std::time::Duration;

use serde_json::{Number, json};

use super::{SHOWN_TURNS, Speaker, TEXT_CHARS, duration_text, usd_text};
use crate::{Stopped, ToolKind, ToolRecord, Transcript, TranscriptTurn, UserLine};

/// A row's turn, speaker, text and numbers.
type Shown<'a> = (Option<usize>, &'a str, &'a str, &'a str);

fn called(name: &str, error: Option<&str>) -> ToolRecord {
    ToolRecord {
        id: format!("call_{name}"),
        name: name.to_owned(),
        args: json!({"orderId": "4411"}),
        result: if error.is_some() { json!(null) } else { json!({"status": "processing"}) },
        error: error.map(str::to_owned),
        kind: error.is_none().then_some(ToolKind::Call),
        exchange: None,
    }
}

fn answered(text: &str, tools: Vec<ToolRecord>) -> TranscriptTurn {
    let reason = if tools.is_empty() { "stop" } else { "tool_calls" };
    TranscriptTurn {
        exchange: 0,
        text: text.to_owned(),
        finish_reason: Some(reason.to_owned()),
        model: None,
        elapsed_ms: 640,
        first_token_ms: None,
        usage: json!({"inputTokens": 210, "outputTokens": 18}),
        cost: Number::from_f64(0.0004),
        tools,
        user: None,
    }
}

fn whole(turns: Vec<TranscriptTurn>) -> Transcript {
    Transcript {
        stopped: Stopped::Answered,
        elapsed_ms: 2_140,
        opening: Some("Where is order 4411?\nCancel it.".to_owned()),
        turns,
        usage: json!({}),
        cost: Number::from_f64(0.0012),
        user: None,
    }
}

#[test]
fn the_headline_counts_turns_and_calls_and_names_each_tool_once() {
    let first = answered("", vec![called("lookupOrder", None), called("cancelOrder", None)]);
    let again = answered("", vec![called("lookupOrder", None)]);
    let transcript = whole(vec![first, again, answered("Cancelled.", Vec::new())]);
    assert_eq!(transcript.headline(), "3 turns · 3 tool calls (lookupOrder, cancelOrder) · answered · 2.1s · $0.0012");
    let unpriced = Transcript { cost: None, ..whole(vec![answered("Hi.", Vec::new())]) };
    assert_eq!(unpriced.headline(), "1 turn · 0 tool calls · answered · 2.1s");
}

#[test]
fn rows_show_the_opening_each_turn_with_its_numbers_and_each_tool_result_or_error() {
    let first = answered("", vec![called("lookupOrder", None), called("sendEmail", Some("unknown tool sendEmail"))]);
    let mut last = answered("Your order is cancelled.", Vec::new());
    last.user = Some(UserLine { text: "###STOP###".to_owned(), usage: json!({}), cost: None });
    let shown = whole(vec![first, last]).rows();
    let words: Vec<Shown<'_>> =
        shown.rows.iter().map(|row| (row.turn, row.speaker.key(), row.text.as_str(), row.meta.as_str())).collect();
    assert_eq!(words[0], (None, "user", "Where is order 4411?\u{fffd}Cancel it.", ""), "one line");
    let calls = r#"→ lookupOrder {"orderId":"4411"}  → sendEmail {"orderId":"4411"}"#;
    assert_eq!(words[1], (Some(1), "assistant", calls, "640ms · 210/18 tok · $0.0004"));
    assert_eq!(words[2], (None, "tool", r#"lookupOrder ← {"status":"processing"}"#, "call"));
    assert_eq!(words[3], (None, "tool", "sendEmail ✕ unknown tool sendEmail", "no entry"));
    assert!(shown.rows[3].failed && !shown.rows[2].failed);
    assert_eq!(words[4], (Some(2), "assistant", "Your order is cancelled.", "640ms · 210/18 tok · $0.0004 · stop"));
    assert_eq!((words[5].1, words[5].2), ("user", "###STOP###"));
    assert_eq!((shown.more, Speaker::Tool.key()), (0, "tool"));
}

#[test]
fn rows_cut_long_texts_and_show_at_most_twenty_turns() {
    let long = "x".repeat(TEXT_CHARS + 50);
    let turns = (0..SHOWN_TURNS + 3).map(|_| answered(&long, Vec::new())).collect();
    let shown = whole(turns).rows();
    assert_eq!(shown.more, 3);
    assert_eq!(shown.rows.iter().filter(|row| row.speaker == Speaker::Assistant).count(), SHOWN_TURNS);
    assert_eq!(shown.rows[1].text.chars().count(), TEXT_CHARS + 1, "cut, with …");
    assert!(shown.rows[1].text.ends_with('…'));
}

#[test]
fn durations_and_costs_read_as_people_say_them() {
    let said: Vec<String> = [840, 6_400, 125_000].map(|ms| duration_text(Duration::from_millis(ms))).into();
    assert_eq!(said, ["840ms", "6.4s", "2m 5s"]);
    assert_eq!(
        (usd_text(0.021_34), usd_text(0.000_01), usd_text(0.0)),
        ("$0.0213".to_owned(), "<$0.0001".to_owned(), "$0.0000".to_owned())
    );
}

#[test]
fn picodollars_read_as_exact_usd() {
    assert_eq!(super::picodollars_usd(15_000_000).to_bits(), 1.5e-5_f64.to_bits());
    assert_eq!(super::picodollars_usd(2_000_000_000_000).to_bits(), 2.0_f64.to_bits());
    assert_eq!(super::picodollars_usd(0).to_bits(), 0.0_f64.to_bits());
}
