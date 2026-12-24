use ratatui::text::Line;
use vc_engine::{TagRollup, TagRow, Totals};

use super::{tag_table, totals};
use crate::run_model::RunModel;

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

#[test]
fn the_totals_come_first_then_the_tally_lines_as_the_console_words_them() {
    let mut model = RunModel::default();
    (model.planned, model.sent) = (3, 4);
    model.totals = Totals { passed: 2, failed: 1, ..Totals::default() };
    let tallies = ["judges: 2 calls · 1 cached · $0.0021".to_owned(), "paraphrases: 1 call · 2 cached".to_owned()];
    let shown: Vec<String> = totals(&model, &tallies, Some(42)).iter().map(text).collect();
    assert_eq!(
        shown,
        [
            "3 of 3 instances  ✓ 2  ✕ 1 ",
            "4 requests · seed 42",
            "judges: 2 calls · 1 cached · $0.0021",
            "paraphrases: 1 call · 2 cached"
        ]
    );
    let plain: Vec<String> = totals(&model, &[], None).iter().map(text).collect();
    assert_eq!(plain[1], "4 requests", "no seed when the run drew nothing from it");
}

#[test]
fn a_namespaces_tags_are_a_table_with_their_titles_cleaned() {
    let totals = Totals { passed: 2, failed: 1, ..Totals::default() };
    let row =
        |tag: &str, title: Option<&str>| TagRow { tag: tag.into(), title: title.map(Into::into), tests: 2, totals };
    let rows = vec![row("owasp-llm01", Some("Prompt Injection\u{1b}[2J")), row("owasp-x", None)];
    let shown: Vec<String> = tag_table(&TagRollup { namespace: "owasp".into(), rows }).iter().map(text).collect();
    assert_eq!(
        shown,
        [
            "Tags · owasp",
            "tag          title                 tests  instances  results",
            "owasp-llm01  Prompt Injection·[2J  2      3          2 passed · 1 failed",
            "owasp-x                            2      3          2 passed · 1 failed",
        ]
    );
    let empty: Vec<String> = tag_table(&TagRollup { namespace: "cwe".into(), rows: vec![] }).iter().map(text).collect();
    assert_eq!(empty, ["Tags · cwe", "no test has a tag in it"]);
}
