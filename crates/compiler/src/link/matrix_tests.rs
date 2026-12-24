use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed;

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    body: {model: '${var.model}'}\n";

/// A test file of one test, `answers`, calling `ask` with `more` keys.
fn tests(more: &str) -> String {
    format!("tests:\n  - id: answers\n    call: feed#ask\n{more}")
}

fn found(more: &str) -> Vec<Diagnostic> {
    feed(APIS, &tests(more)).diagnostics.iter().cloned().collect()
}

fn said(more: &str) -> Vec<(Code, String)> {
    found(more).into_iter().map(|found| (found.code, found.message)).collect()
}

#[test]
fn a_matrix_of_distinct_literal_scalars_is_clean() {
    assert_eq!(said("    matrix: {model: [o3, gpt-6], stream: [true, false], seed: [1, 2]}\n"), []);
}

#[test]
fn an_empty_list_or_a_list_or_map_value_is_v2223() {
    assert_eq!(
        said("    matrix: {model: []}\n"),
        [(Code::V2223, "the matrix var `model` is an empty list, which makes no cell".to_owned())]
    );
    let nested = said("    matrix: {model: [o3, [a, b]]}\n");
    assert_eq!(nested, [(Code::V2223, "a matrix value is text, a number or a flag, not a list or a map".to_owned())]);
}

#[test]
fn a_duplicate_value_is_v2223_and_the_fix_deletes_it() {
    let found = found("    matrix: {model: [o3, gpt-6, o3]}\n");
    let [duplicate] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(duplicate.code, Code::V2223);
    let fix = duplicate.fixes.first().unwrap();
    let mut text = tests("    matrix: {model: [o3, gpt-6, o3]}\n");
    text.replace_range(fix.edits[0].range.clone(), &fix.edits[0].new_text);
    assert!(text.contains("    matrix: {model: [o3, gpt-6]}\n"), "{text}");
}

#[test]
fn the_duplicate_fix_deletes_a_block_item_with_its_line() {
    let block = "    matrix:\n      model:\n        - o3\n        - gpt-6\n        - o3\n      seed: [1]\n";
    let found = found(block);
    let [duplicate] = found.as_slice() else { panic!("{found:?}") };
    let fix = duplicate.fixes.first().unwrap();
    let mut text = tests(block);
    text.replace_range(fix.edits[0].range.clone(), &fix.edits[0].new_text);
    assert_eq!(text, tests("    matrix:\n      model:\n        - o3\n        - gpt-6\n      seed: [1]\n"));
    let reparsed: Vec<Diagnostic> = feed(APIS, &text).diagnostics.iter().cloned().collect();
    assert!(reparsed.is_empty(), "{reparsed:?}");
}

#[test]
fn more_than_64_cells_or_8_vars_is_v2223() {
    let wide = "    matrix: {model: [1, 2, 3, 4, 5, 6, 7, 8, 9], b: [1, 2, 3, 4, 5, 6, 7, 8]}\n";
    assert_eq!(said(wide), [(Code::V2223, "a matrix takes at most 8 vars and 64 cells".to_owned())]);
    let many = "    matrix: {model: [1], b: [1], c: [1], d: [1], e: [1], f: [1], g: [1], h: [1], i: [1]}\n";
    assert_eq!(said(many)[0].0, Code::V2223);
}

#[test]
fn a_matrix_var_also_in_vars_is_v2223() {
    let found = said("    vars: {model: o3}\n    matrix: {model: [o3, gpt-6]}\n");
    assert_eq!(
        found,
        [(Code::V2223, "the matrix var `model` is a test var: a cell's value takes its place".to_owned())]
    );
}

#[test]
fn a_template_in_a_matrix_is_v2302() {
    let found = said("    matrix: {model: ['${var.default}', o3]}\n");
    assert!(found.iter().any(|(code, _)| *code == Code::V2302), "{found:?}");
}

#[test]
fn a_matrix_var_named_like_a_column_hides_it_v4019() {
    let found = said("    matrix: {model: [o3]}\n    examples: [{model: x, q: a}]\n");
    assert_eq!(found, [(Code::V4019, "the matrix var `model` hides the example column `model`".to_owned())]);
}

#[test]
fn a_baseline_cell_must_be_in_the_matrix() {
    let outside = said(
        "    matrix: {model: [o3, gpt-6]}\n    examples: [{q: a}]\n    summary: {baseline: {cell: {model: claude}}}\n",
    );
    assert_eq!(outside, [(Code::V2223, "the matrix has no cell with `model` set to this value".to_owned())]);
    let unknown =
        said("    matrix: {model: [o3]}\n    examples: [{q: a}]\n    summary: {baseline: {cell: {size: big}}}\n");
    assert_eq!(unknown[0].0, Code::V2223);
    let none = said("    vars: {model: o3}\n    examples: [{q: a}]\n    summary: {baseline: {cell: {model: o3}}}\n");
    assert_eq!(none[0], (Code::V2223, "`baseline.cell` names a matrix cell, and the test has no `matrix`".to_owned()));
}

#[test]
fn a_baseline_takes_exactly_one_of_cell_and_test() {
    let both = said("    vars: {model: o3}\n    summary: {baseline: {cell: {model: o3}, test: other}}\n");
    assert!(both.iter().any(|(code, _)| *code == Code::V2223), "{both:?}");
    let neither = said("    vars: {model: o3}\n    summary: {baseline: {}}\n");
    assert!(neither.iter().any(|(code, _)| *code == Code::V2223), "{neither:?}");
}

#[test]
fn a_baseline_test_exists_is_another_test_and_pairs_by_row() {
    let rows = "    vars: {model: o3}\n    examples: [{q: a}]\n";
    let unknown = said(&format!("{rows}    summary: {{baseline: {{test: missing}}}}\n"));
    assert_eq!(unknown, [(Code::V2003, "unknown test `feed.live#missing`".to_owned())]);
    let own = said(&format!("{rows}    summary: {{baseline: {{test: answers}}}}\n"));
    assert_eq!(own, [(Code::V2223, "the baseline test is this test: a test is no baseline of itself".to_owned())]);
    let other = format!(
        "{rows}    summary: {{baseline: {{test: other}}}}\n  - id: other\n    call: feed#ask\n    vars: {{model: o3}}\n    examples: [{{q: b}}]\n"
    );
    assert_eq!(
        said(&other),
        [(Code::V2223, "the baseline test has other `examples`, so its rows cannot be paired".to_owned())]
    );
}
