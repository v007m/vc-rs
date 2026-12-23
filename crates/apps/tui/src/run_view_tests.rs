use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Widget;
use vc_engine::{TagRollup, TagRow, TestStatus, Totals};

use super::{file_row, first_shown, tags_pane, test_row};
use crate::detail_view::{Shown, check_lines, detail_pane};
use crate::run_model::{CheckLine, FileGroup, Finished};

/// A failed test whose ID, label and location carry an OSC title sequence and a bell.
fn hostile() -> Finished {
    Finished {
        test: "users.crud#a\u{1b}]0;owned\u{7}".to_owned(),
        label: "a\u{1b}]0;owned\u{7}".to_owned(),
        status: TestStatus::Failed,
        key: 0,
        order: (4, 0),
        tags: Vec::new(),
        attempts: 1,
        duration: std::time::Duration::ZERO,
        location: Some("services/users/crud.test.yaml\u{1b}[2J:4".to_owned()),
        reason: None,
        steps: Vec::new(),
        checks: Vec::new(),
        conversations: Vec::new(),
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

#[test]
fn a_test_or_file_named_with_control_characters_cannot_drive_the_terminal() {
    let test = hostile();
    let group = FileGroup { file: "users\u{1b}]0;x".to_owned(), tests: vec![test.clone()], waiting: Vec::new() };
    assert_eq!(text(&file_row(&group)), "▾ users·]0;x  ✕ 1 ");
    assert_eq!(text(&test_row(&test, false)), "  ✕ a·]0;owned·  0ms");
    let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 6));
    let sources = std::collections::HashMap::new();
    let shown = Shown { tools_open: false, diffs_folded: false, sources: &sources, step: None };
    detail_pane(Some(&test), None, &shown).render(buffer.area, &mut buffer);
    let shown: String = buffer.content().iter().map(ratatui::buffer::Cell::symbol).collect();
    assert!(!shown.contains(['\u{1b}', '\u{7}']), "{shown}");
    for cleaned in ["a·]0;owned·", "users.crud#a·]0;owned·", "crud.test.yaml·[2J:4"] {
        assert!(shown.contains(cleaned), "{cleaned} in {shown}");
    }
}

#[test]
fn only_the_rows_in_view_are_drawn_the_chosen_one_last_when_it_is_below_the_first_screen() {
    assert_eq!(first_shown(None, 10), 0, "nothing chosen: the top");
    assert_eq!(first_shown(Some(9), 10), 0, "in view on the first screen");
    assert_eq!(first_shown(Some(10), 10), 1);
    assert_eq!(first_shown(Some(500), 20), 481, "the chosen row is the last of the 20 shown");
}

#[test]
fn a_score_check_shows_its_value_after_its_label_and_its_reason_under_it() {
    let check = CheckLine {
        passed: false,
        label: "scores.citesPolicy".to_owned(),
        line: Some(9),
        at: None,
        diff: None,
        detail: Some("expected {\"$gte\":0.75}, got 0.5 (2 of 4 terms)".to_owned()),
        score: Some("0.50".to_owned()),
        unknown: false,
        critique: None,
    };
    let lines: Vec<String> = check_lines(&check).iter().map(text).collect();
    assert_eq!(lines, ["✕ scores.citesPolicy 0.50 :9", "    expected {\"$gte\":0.75}, got 0.5 (2 of 4 terms)"]);
    let measured = CheckLine { passed: true, detail: None, score: Some("0.82 measured".to_owned()), ..check };
    assert_eq!(check_lines(&measured).iter().map(text).collect::<Vec<_>>(), ["✓ scores.citesPolicy 0.82 measured :9"]);
}

#[test]
fn an_unknown_score_is_marked_and_a_held_judge_score_shows_its_critique() {
    let unknown = CheckLine {
        passed: true,
        label: "scores.grounded".to_owned(),
        line: Some(12),
        at: None,
        diff: None,
        detail: None,
        score: Some("unknown".to_owned()),
        unknown: true,
        critique: Some("unknown: the run's judge budget is spent: 2 of 2 calls (judges#strict)".to_owned()),
    };
    let lines = check_lines(&unknown);
    let shown: Vec<String> = lines.iter().map(text).collect();
    assert_eq!(
        shown,
        ["? scores.grounded unknown :12", "    unknown: the run's judge budget is spent: 2 of 2 calls (judges#strict)"]
    );
    assert_eq!(lines[0].spans[0].style, crate::theme::WARN, "the mark is a warning's");
    let cached = CheckLine {
        unknown: false,
        score: Some("1.00 cached".to_owned()),
        critique: Some("pass: polite and plain. (judges#strict)".to_owned()),
        ..unknown
    };
    let shown: Vec<String> = check_lines(&cached).iter().map(text).collect();
    assert_eq!(shown, ["✓ scores.grounded 1.00 cached :12", "    pass: polite and plain. (judges#strict)"]);
}

#[test]
fn a_finished_runs_tags_show_before_a_test_is_chosen_with_their_titles() {
    let totals = Totals { passed: 2, failed: 1, ..Totals::default() };
    let row =
        TagRow { tag: "owasp-llm01".to_owned(), title: Some("Prompt Injection\u{1b}[2J".to_owned()), tests: 2, totals };
    let rollups = [TagRollup { namespace: "owasp".to_owned(), rows: vec![row] }];
    let mut buffer = Buffer::empty(Rect::new(0, 0, 90, 6));
    tags_pane(&rollups).render(buffer.area, &mut buffer);
    let shown: String = buffer.content().iter().map(ratatui::buffer::Cell::symbol).collect();
    assert!(!shown.contains('\u{1b}'), "{shown}");
    for part in
        [" Tags ", "by tag (owasp)", "owasp-llm01 Prompt Injection·[2J  2 tests · 3 instances · 2 passed · 1 failed"]
    {
        assert!(shown.contains(part), "{part} in {shown}");
    }
}
