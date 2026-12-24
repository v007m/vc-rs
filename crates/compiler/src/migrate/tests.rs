use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::SourceFileId;
use vc_parser::{Document, Node, Syntax};

use super::run;
use crate::shape_check;
use crate::shapes::{Key, Renamed, Shape, Ty, Written, key, renamed, renamed_value};

fn body() -> &'static Shape {
    const KEYS: &[Key] = &[key("size", Ty::Int).doc("d"), key("other", Ty::Int).doc("d")];
    const SHAPE: Shape = Shape::new("probeBody", "", KEYS);
    &SHAPE
}

/// `keep: true` is `cleanup: false`, and the other way round.
fn inverted(value: &Node) -> Option<Written> {
    let kept = value.as_scalar()?.text == "true";
    Some(vec![("cleanup".to_owned(), (!kept).to_string())])
}

/// `both: x` is two keys.
fn split(value: &Node) -> Option<Written> {
    value
        .as_scalar()
        .map(|_| vec![("cleanup".to_owned(), "true".to_owned()), ("reuseOnly".to_owned(), "[a, b]".to_owned())])
}

/// `gone: x` is dropped, as a value.
fn dropped(value: &Node) -> Option<Written> {
    value.as_scalar().map(|_| Vec::new())
}

fn probe() -> &'static Shape {
    const KEYS: &[Key] = &[
        key("id", Ty::Id).doc("d"),
        key("name", Ty::Text).doc("d"),
        key("cleanup", Ty::Bool).doc("d"),
        key("reuseOnly", Ty::Value).doc("d"),
        key("body", Ty::Obj(body)).doc("d"),
        key("mode", Ty::Enum(&["fast", "slow"])).doc("d"),
    ];
    const SHAPE: Shape = Shape::new("probe", "", KEYS).renamed(&[
        renamed("old", Renamed::Key("name"), "D1"),
        renamed("keep", Renamed::Value(inverted), "D2"),
        renamed("both", Renamed::Value(split), "D3"),
        renamed("gone", Renamed::Value(dropped), "D4"),
        renamed("size", Renamed::Path(&["body", "size"]), "D5"),
        renamed("legacy", Renamed::Removed("it did nothing"), "D6"),
        renamed_value("mode", ("quick", "fast"), "D7"),
    ]);
    &SHAPE
}

fn migrate(text: &str) -> (Node, Diagnostics) {
    let (root, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, text);
    let mut root = root.unwrap();
    let found = run(&mut root, probe(), (text, Syntax::Yaml));
    (root, found)
}

fn edits(fix: &Fix) -> &[TextEdit] {
    &fix.edits
}

/// `text` with the first fix of each diagnostic, certain or not, applied.
fn applied(text: &str, found: &Diagnostics) -> String {
    let edits: Vec<TextEdit> =
        found.iter().flat_map(|d| d.fixes.first().map(edits).unwrap_or_default()).cloned().collect();
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, text).unwrap();
    document.apply(&edits).unwrap().text().to_owned()
}

fn only(found: &Diagnostics) -> &Diagnostic {
    assert_eq!(found.iter().count(), 1, "{:?}", found.iter().map(|d| &d.message).collect::<Vec<_>>());
    found.iter().next().unwrap()
}

fn underlined<'t>(text: &'t str, found: &Diagnostic) -> &'t str {
    &text[found.primary.span.byte_range()]
}

#[test]
fn renames_a_key_and_keeps_its_span() {
    let text = "id: a\nold: x\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert_eq!((found.code, underlined(text, found)), (Code::V1019, "old"));
    assert!(found.help[0].contains("`name`") && !found.help[0].contains("(D"), "{:?}", found.help);
    assert!(found.fixes[0].certain);
    assert_eq!(root.get("name").and_then(Node::as_str), Some("x"));
    assert_eq!(root.entry("name").map(|entry| &text[entry.key_span.byte_range()]), Some("old"));
    assert_eq!(applied(text, &Diagnostics::from_iter([found.clone()])), "id: a\nname: x\n");
}

#[test]
fn reports_the_old_key_by_hand_when_the_new_one_is_written() {
    let text = "name: a\nold: x\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert_eq!((found.code, underlined(text, found)), (Code::V1019, "old"));
    assert!(found.fixes.is_empty(), "no certain fix: the author merges by hand");
    assert_eq!(found.help, ["merge it into `name` by hand: `name` is already written"]);
    assert!(root.get("old").is_none() && root.get("name").is_some(), "one diagnostic, not also an unknown key");
}

#[test]
fn rewrites_a_value_and_its_key() {
    let text = "keep: true\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert!(found.fixes[0].certain && found.help[0].contains("cleanup: false"));
    assert_eq!(root.get("cleanup").and_then(|v| v.as_scalar()).map(|s| s.text.as_str()), Some("false"));
    assert_eq!(applied(text, &Diagnostics::from_iter([found.clone()])), "cleanup: false\n");
}

#[test]
fn splits_a_value_into_two_keys() {
    let text = "id: a\nboth: x\nname: n\n";
    let (root, found) = migrate(text);
    assert_eq!(
        root.entries().iter().map(|e| e.key.as_str()).collect::<Vec<_>>(),
        ["id", "cleanup", "reuseOnly", "name"]
    );
    assert_eq!(root.get("reuseOnly").map(|v| v.items().len()), Some(2));
    assert_eq!(applied(text, &found), "id: a\ncleanup: true\nreuseOnly: [a, b]\nname: n\n");
}

#[test]
fn removes_an_entry_by_value_or_by_name() {
    for (text, after) in [("id: a\ngone: x\n", "id: a\n"), ("id: a\nlegacy: 1\nname: n\n", "id: a\nname: n\n")] {
        let (root, found) = migrate(text);
        assert!(only(&found).fixes[0].certain);
        assert!(root.get("gone").is_none() && root.get("legacy").is_none());
        assert_eq!(applied(text, &found), after);
    }
}

#[test]
fn a_value_rewrite_says_what_it_became_or_where_its_keys_went() {
    let message = |text: &str| only(&migrate(text).1).message.clone();
    assert_eq!(message("both: x\n"), "`both: x` is now `cleanup: true, reuseOnly: [a, b]`");
    assert_eq!(message("id: a\ngone: x\n"), "`gone` is written another way now");
    assert_eq!(message("both: |\n  x\n"), "`both` moved to `cleanup`, `reuseOnly`");
}

#[test]
fn moves_a_block_value_whole_into_a_block_that_is_absent_or_written() {
    let cases = [
        ("id: a\nsize:\n  $lt: 2\n", "id: a\nbody:\n  size:\n    $lt: 2\n", true),
        ("id: a\nbody:\n  other: 1\nsize:\n  $lt: 2\n", "id: a\nbody:\n  other: 1\n  size:\n    $lt: 2\n", true),
    ];
    for (text, after, certain) in cases {
        let (_, found) = migrate(text);
        assert_eq!(only(&found).fixes[0].certain, certain, "{text}");
        assert_eq!(applied(text, &found), after);
    }
}

#[test]
fn renames_an_enum_word_in_the_quotes_it_was_written_in() {
    for (text, after) in [("mode: quick\n", "mode: fast\n"), ("mode: \"quick\"\n", "mode: \"fast\"\n")] {
        let (root, found) = migrate(text);
        assert_eq!(underlined(text, only(&found)), &text[6..text.len() - 1]);
        assert_eq!(root.get("mode").and_then(Node::as_str), Some("fast"));
        assert_eq!(applied(text, &found), after);
    }
    assert!(migrate("mode: fast\n").1.is_empty());
}

#[test]
fn moves_a_key_into_a_map_that_is_not_written_with_a_certain_fix() {
    let text = "id: a\nsize: 5\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert!(found.fixes[0].certain);
    assert_eq!(
        root.get("body").and_then(|body| body.get("size")).and_then(|v| v.as_scalar()).map(|s| s.text.as_str()),
        Some("5")
    );
    assert!(root.get("size").is_none());
    assert_eq!(applied(text, &Diagnostics::from_iter([found.clone()])), "id: a\nbody:\n  size: 5\n");
}

#[test]
fn moves_the_last_line_of_a_file_without_a_final_newline() {
    let text = "id: a\nsize: 5";
    let (_, found) = migrate(text);
    assert_eq!(applied(text, &found), "id: a\nbody:\n  size: 5\n");
}

#[test]
fn size_moves_into_body_with_a_certain_fix() {
    let text = "size: 5\nbody:\n  other: 1\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert!(found.fixes[0].certain);
    assert_eq!(root.get("body").map(|body| body.entries().len()), Some(2));
    assert_eq!(applied(text, &Diagnostics::from_iter([found.clone()])), "body:\n  other: 1\n  size: 5\n");
}

#[test]
fn moves_a_key_into_a_written_flow_map_with_a_certain_fix() {
    let text = "size: 5\nbody: {other: 1}\n";
    let (_, found) = migrate(text);
    assert!(only(&found).fixes[0].certain);
    assert_eq!(applied(text, &found), "body: {other: 1, size: 5}\n");
}

#[test]
fn leaves_a_key_whose_target_is_blocked_and_reports_one_whose_target_is_taken() {
    let (root, found) = migrate("size: 5\nbody: text\n");
    assert!(found.is_empty() && root.get("size").is_some());
    let text = "size: 5\nbody:\n  size: 1\n";
    let (root, found) = migrate(text);
    let found = only(&found);
    assert_eq!((found.code, underlined(text, found)), (Code::V1019, "size"));
    assert!(found.fixes.is_empty() && root.get("size").is_none());
}

#[test]
fn a_move_in_a_flow_map_has_no_fix_but_still_migrates() {
    let text = "{id: a, size: 5}\n";
    let (root, found) = migrate(text);
    assert!(only(&found).fixes.is_empty() && root.get("body").is_some());
}

#[test]
fn later_diagnostics_point_at_the_text_the_author_wrote() {
    let text = "old: x\nsize: abc\nbad: 1\nmode: quick\n";
    let (root, found) = migrate(text);
    assert_eq!(found.iter().count(), 3);
    let walk = shape_check::check(&root, probe());
    let at: Vec<(Code, &str)> = walk.diagnostics.iter().map(|d| (d.code, underlined(text, d))).collect();
    assert_eq!(at, [(Code::V1004, "bad"), (Code::V2302, "abc")]);
}

#[test]
fn a_migrated_file_is_clean_after_its_fixes_are_applied() {
    let text = "id: a\nold: x\nkeep: true\nsize: 5\nmode: quick\nlegacy: 1\n";
    let (_, found) = migrate(text);
    assert_eq!(found.iter().count(), 5);
    let fixed = applied(text, &found.iter().filter(|d| d.fixes[0].certain).cloned().collect());
    let (root, again) = migrate(&fixed);
    assert!(again.is_empty(), "{fixed}");
    assert!(shape_check::check(&root, probe()).diagnostics.is_empty(), "{fixed}");
}

#[test]
fn a_json_source_migrates_with_fixes_of_one_replaced_span_only() {
    let parse = |text: &str| vc_parser::parse(SourceFileId::new(0), Syntax::Json, text).0.unwrap();
    let text = "{\"id\": \"a\", \"old\": 1, \"keep\": true, \"mode\": \"quick\"}";
    let mut root = parse(text);
    let found = run(&mut root, probe(), (text, Syntax::Json));
    assert_eq!(found.iter().count(), 3);
    assert!(root.get("name").is_some() && root.get("cleanup").is_some());
    let fixes: Vec<usize> = found.iter().map(|d| d.fixes.len()).collect();
    assert_eq!(fixes, [1, 0, 1]);
    let key_fix = &found.iter().next().unwrap().fixes[0];
    assert_eq!(key_fix.edits[0].new_text, "\"name\"");
}

#[test]
fn migration_help_has_no_decision_number() {
    for text in ["old: x\n", "keep: true\n", "both: x\n", "gone: x\n", "size: 1\n", "legacy: x\n", "mode: quick\n"] {
        let (_, found) = migrate(text);
        for help in found.iter().flat_map(|found| found.help.iter()) {
            assert!(!help.contains("(D") && !help.contains(" D1"), "{text:?}: {help}");
        }
    }
}

#[test]
fn a_json_help_escapes_quotes_backslashes_and_control_characters() {
    let pairs = vec![("note".to_owned(), r#""a\nb\tc\u0001 \"q\" \\""#.to_owned())];
    let help = super::apply::json_help(&pairs);
    assert_eq!(help, r#"write `"note": "a\nb\tc\u0001 \"q\" \\"` by hand"#);
    let written = help.strip_prefix("write `").and_then(|rest| rest.strip_suffix("` by hand")).unwrap();
    let read: serde_json::Value = serde_json::from_str(&format!("{{{written}}}")).unwrap();
    assert_eq!(read["note"], "a\nb\tc\u{1} \"q\" \\");
}
