use vc_diagnostics::{Category, Code, Diagnostic};
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";

const APIS: &str = "apis:\n  - id: find\n    path: /users\n    query: {q: '${var.term}'}\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn diagnosed(tests: &str) -> Vec<Diagnostic> {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", APIS),
        file("services/users/crud.test.yaml", tests),
    ];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().filter(|found| found.code.category() != Category::Lifecycle).cloned().collect()
}

fn codes(tests: &str) -> Vec<Code> {
    diagnosed(tests).iter().map(|found| found.code).collect()
}

#[test]
fn a_column_is_a_var_with_no_vars_block() {
    let tests =
        "tests:\n  - id: findsUsers\n    call: users#find\n    examples:\n      - term: ana\n      - term: bo\n";
    assert_eq!(codes(tests), []);
    let unset = "tests:\n  - id: findsUsers\n    call: users#find\n    examples:\n      - other: ana\n";
    assert_eq!(codes(unset), [Code::V2101]);
}

#[test]
fn a_column_from_rows_known_only_at_run_time_is_any_var() {
    let tests = "tests:\n  - id: findsUsers\n    call: users#find\n    examples: ${dataset.terms}\n";
    assert_eq!(codes(tests), [], "a dataset that is not there is not this check's business");
}

#[test]
fn a_test_var_that_repeats_a_column_warns_with_a_fix_that_deletes_it() {
    let tests = concat!(
        "tests:\n  - id: findsUsers\n    call: users#find\n    vars:\n      term: ${example.term}\n",
        "    examples:\n      - term: ana\n",
    );
    let found = diagnosed(tests);
    let [hidden] = found.as_slice() else { panic!("one V4019: {found:?}") };
    assert_eq!((hidden.code, hidden.primary.span.start.line), (Code::V4019, 5));
    let [fix] = &hidden.fixes[..] else { panic!("one fix: {hidden:?}") };
    assert!(!fix.certain);
    let range = fix.edits[0].range.clone();
    assert_eq!(&tests[range], "    vars:\n      term: ${example.term}\n");
}

#[test]
fn a_test_var_that_changes_a_column_warns_without_a_fix() {
    let tests = concat!(
        "tests:\n  - id: findsUsers\n    call: users#find\n    vars:\n      term: fixed\n      other: 1\n",
        "    examples:\n      - term: ana\n",
    );
    let found = diagnosed(tests);
    let [hidden] = found.as_slice() else { panic!("one V4019: {found:?}") };
    assert_eq!(hidden.code, Code::V4019);
    assert_eq!(hidden.fixes.len(), 0);
}

#[test]
fn the_example_root_still_reads_a_column() {
    let tests = concat!(
        "tests:\n  - id: findsUsers\n    call: users#find\n    vars:\n      term: ${example.name}\n",
        "    examples:\n      - name: ana\n",
    );
    assert_eq!(codes(tests), []);
}

#[test]
fn rows_with_no_row_yet_name_no_columns_so_any_var_may_be_one() {
    let tests =
        "tests:\n  - id: findsUsers\n    call: users#find\n    examples: []\n    vars: {other: '${example.term}'}\n";
    assert_eq!(codes(tests), [], "an empty file waiting for rows, such as the safety suite's harmful.jsonl");
}
