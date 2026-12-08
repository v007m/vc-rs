//! A test's `auth`, `headers`, `query` and `expect` written beside `steps` are read as `defaults`
//! (D851), reported as V1019, and the fix gives a file with none; the four fold into one block.

use vc_model::FileKind;

use crate::shapes::migrated_tests::{fixed, migrated};

const STEPS: &str = "    steps:\n      - call: users#make\n";

fn tests(head: &str) -> String {
    format!("tests:\n  - id: makes\n{head}{STEPS}")
}

#[test]
fn headers_beside_steps_move_into_defaults() {
    let (text, left) = fixed(FileKind::Test, &tests("    headers: {x-a: '1'}\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("defaults: {headers: {x-a: \"1\"}}"), "{text}");
    assert_eq!(text.matches("headers").count(), 1, "{text}");
}

#[test]
fn the_four_keys_fold_into_one_defaults_in_any_order() {
    let head = "    expect: {status: 201}\n    auth: admin\n    query:\n      page: 2\n    headers: {x-a: '1'}\n";
    let (text, left) = fixed(FileKind::Test, &tests(head));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert_eq!(text.matches("defaults:").count(), 1, "{text}");
    let parts =
        ["expect:\n        status: 201", "auth: admin", "query:\n        page: 2", "headers:\n        x-a: \"1\""];
    for part in parts {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("\n    auth:") && !text.contains("\n    headers:"), "{text}");
}

#[test]
fn a_block_of_checks_moves_whole() {
    let head = "    expect:\n      status: 201\n      body:\n        match: {id: 1}\n";
    let (text, left) = fixed(FileKind::Test, &tests(head));
    assert!(left.is_empty(), "{left:?}\n{text}");
    let block =
        "    defaults:\n      expect:\n        status: 201\n        body:\n          match:\n            id: 1\n";
    assert!(text.contains(block), "a block moved stays a block:\n{text}");
}

#[test]
fn defaults_move_keeps_block_style() {
    let head = "    auth: {use: partnerLogin}\n    headers:\n      x-a: b\n    expect:\n      status: 201\n";
    let (text, left) = fixed(FileKind::Test, &tests(head));
    assert!(left.is_empty(), "{left:?}\n{text}");
    let block = "    defaults:\n      auth:\n        use: partnerLogin\n      headers:\n        x-a: b\n      expect:\n        status: 201\n";
    assert!(text.contains(block), "block sources give a block:\n{text}");
}

#[test]
fn a_flow_map_moves_as_a_flow_map_and_a_block_one_keeps_its_indent_in_a_list() {
    let (text, _) = fixed(FileKind::Test, &tests("    expect: {status: 201, body: {id: 1}}\n"));
    assert!(text.contains("defaults: {expect: {status: 201, body: {id: 1}}}"), "{text}");
    let nested = "tests:\n  - id: a\n    headers:\n      x-a: '1'\n    steps:\n      - call: users#make\n";
    let (text, left) = fixed(FileKind::Test, nested);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("    defaults:\n      headers:\n        x-a: \"1\"\n    steps:"), "{text}");
}

#[test]
fn a_test_with_a_call_keeps_its_own_keys_and_defaults_are_not_old() {
    let own = "tests:\n  - id: reads\n    call: users#get\n    headers: {x-a: '1'}\n    expect: {status: 200}\n";
    assert!(migrated(FileKind::Test, own).1.is_empty());
    let new = tests("    defaults:\n      headers: {x-a: '1'}\n");
    assert!(migrated(FileKind::Test, &new).1.is_empty());
}

#[test]
fn keys_beside_a_written_defaults_stay_for_the_lint_to_report() {
    let head = "    defaults:\n      auth: admin\n    headers: {x-a: '1'}\n";
    assert!(migrated(FileKind::Test, &tests(head)).1.is_empty(), "no V1019 when it cannot be folded");
}
