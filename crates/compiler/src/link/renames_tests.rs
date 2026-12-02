//! V1019 for the renames P4 makes outside the migration pass (pipes, fakes and the file `id:`),
//! each fixed in every way a scalar is written, then V2215 and V4017.

use vc_diagnostics::{Code, Diagnostic, TextEdit};
use vc_model::{ContentHash, SourceFile, SourceFileId, SourcePath};
use vc_parser::{Document, Syntax};

use crate::CompileInput;

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";
const APIS: &str =
    "apis:\n  - id: get\n    path: /users/1\n  - id: put\n    path: /users/${var.id}\n    vars:\n      id: u1\n";
const TESTS: &str = "services/users/crud.test.yaml";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn compile(apis: &str, tests: &str) -> Vec<Diagnostic> {
    let files =
        vec![file("vibranium.config.yaml", CONFIG), file("services/users/users.api.yaml", apis), file(TESTS, tests)];
    crate::compile(CompileInput { files, ..CompileInput::default() }).diagnostics.iter().cloned().collect()
}

fn codes(found: &[Diagnostic]) -> Vec<Code> {
    found.iter().map(|found| found.code).collect()
}

/// `tests` with every certain fix of `found` applied, as `vc check --fix` does.
fn fixed(tests: &str, found: &[Diagnostic]) -> String {
    let edits: Vec<TextEdit> = found
        .iter()
        .flat_map(|found| found.fixes.iter().filter(|fix| fix.certain))
        .flat_map(|fix| fix.edits.clone())
        .collect();
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, tests).unwrap();
    document.apply(&edits).unwrap().text().to_owned()
}

/// One test with the var `a` set to `value`, written under the key `a:`.
fn with_var(value: &str) -> String {
    format!("tests:\n  - id: reads\n    call: users#get\n    vars:\n      a: {value}\n")
}

fn assert_fixes(tests: &str, old: Code, expected_after: &str) {
    let found = compile(APIS, tests);
    assert!(codes(&found).contains(&old), "{tests}: {:?}", codes(&found));
    let after = fixed(tests, &found);
    assert_eq!(after, expected_after, "{tests}");
    let again = compile(APIS, &after);
    assert!(!codes(&again).contains(&Code::V1019), "{after}: {:?}", codes(&again));
    assert!(!again.iter().any(|found| found.code.category() == vc_diagnostics::Category::Syntax), "{after}");
}

#[test]
fn an_old_pipe_name_is_fixed_in_each_scalar_style_that_maps_exactly() {
    let cases = [
        ("${var.baseUrl | base64}", "${var.baseUrl | toBase64}"),
        ("'${var.baseUrl | base64}'", "'${var.baseUrl | toBase64}'"),
        ("\"${var.baseUrl | base64}\"", "\"${var.baseUrl | toBase64}\""),
    ];
    for (old, new) in cases {
        assert_fixes(&with_var(old), Code::V1019, &with_var(new));
    }
}

/// A scalar whose text does not map one to one onto the source (an escape, a doubled quote, a
/// block) is reported without a fix, and `--fix` leaves the file as it is.
#[test]
fn an_old_name_in_a_scalar_that_does_not_map_exactly_is_reported_with_no_fix() {
    let styles = [
        "\"x\\ty ${var.baseUrl | base64}\"",
        "'it''s ${var.baseUrl | base64}'",
        "|\n        ${var.baseUrl | base64}",
        ">\n        ${var.baseUrl | base64}",
        "|-\n        a\n        ${var.baseUrl | base64}\n        b",
        "${fake.internet.userName}",
        "|\n        ${fake.internet.userName}",
    ];
    for value in styles {
        let tests = with_var(value);
        let found = compile(APIS, &tests);
        assert!(codes(&found).contains(&Code::V1019), "{tests}: {:?}", codes(&found));
        let after = fixed(&tests, &found);
        Document::parse(SourceFileId::new(0), Syntax::Yaml, &after).unwrap();
        if value.contains('\n') || value.contains('\\') || value.contains("''") {
            assert_eq!(after, tests, "no fix may rewrite a scalar it cannot place");
        }
    }
}

#[test]
fn each_old_pipe_name_names_its_new_one() {
    for (old, new) in [("json", "fromJson"), ("jsonString", "toJson"), ("base64", "toBase64")] {
        let tests = with_var(&format!("'${{var.baseUrl | {old}}}'"));
        let found: Vec<_> = compile(APIS, &tests).into_iter().filter(|found| found.code == Code::V1019).collect();
        assert_eq!(found.len(), 1, "{old}");
        assert!(found[0].message.contains(new) && found[0].help[0].contains("D870"), "{:?}", found[0]);
        assert_eq!(&tests[found[0].primary.span.byte_range()], old);
    }
}

#[test]
fn the_new_pipe_names_and_url_decode_check_clean() {
    for name in ["toBase64", "fromBase64", "toJson | fromJson", "urlEncode | urlDecode"] {
        let found = compile(APIS, &with_var(&format!("'${{var.baseUrl | {name}}}'")));
        assert!(found.iter().all(|found| found.code != Code::V1019 && found.code != Code::V2308), "{name}: {found:?}");
    }
}

#[test]
fn an_old_fake_name_is_fixed_in_each_scalar_style_that_maps_exactly() {
    let cases = [
        ("${fake.internet.userName}", "${fake.internet.username}"),
        ("'${fake.internet.userName}'", "'${fake.internet.username}'"),
        ("\"${fake.internet.userName}\"", "\"${fake.internet.username}\""),
    ];
    for (old, new) in cases {
        assert_fixes(&with_var(old), Code::V1019, &with_var(new));
    }
}

#[test]
fn a_file_id_that_matches_the_path_is_a_warning_and_its_line_is_deleted() {
    let tests = "id: users.crud\ntests:\n  - id: reads\n    call: users#get\n";
    let found = compile(APIS, tests);
    let old: Vec<_> = found.iter().filter(|found| found.code == Code::V1019).collect();
    assert_eq!(old.len(), 1, "{:?}", codes(&found));
    assert_eq!(&tests[old[0].primary.span.byte_range()], "id");
    let after = fixed(tests, &found);
    assert_eq!(after, "tests:\n  - id: reads\n    call: users#get\n");
    assert!(compile(APIS, &after).iter().all(|found| found.code != Code::V1019 && found.code != Code::V2007));
}

#[test]
fn a_file_id_that_does_not_match_is_an_error_with_the_same_fix() {
    let tests = "tests:\n  - id: reads\n    call: users#get\nid: other.crud\n";
    let found = compile(APIS, tests);
    assert!(codes(&found).contains(&Code::V2007), "{:?}", codes(&found));
    assert_eq!(fixed(tests, &found), "tests:\n  - id: reads\n    call: users#get\n");
}

#[test]
fn a_step_id_is_a_var_name_for_the_values_it_saved() {
    let tests = concat!(
        "tests:\n  - id: reads\n    steps:\n      - id: made\n        call: users#get\n",
        "        save: {userId: '${response.body.id}'}\n",
        "      - call: users#put\n        vars: {id: '${var.made.userId}'}\n",
    );
    assert_eq!(codes(&compile(APIS, tests)), []);
    let unsaved = tests.replace("save: {userId: '${response.body.id}'}", "vars: {x: 1}");
    assert_eq!(codes(&compile(APIS, &unsaved)), [Code::V2101]);
}

#[test]
fn a_step_id_equal_to_a_var_in_scope_is_v2215() {
    let tests =
        "tests:\n  - id: reads\n    vars: {userId: 1}\n    steps:\n      - id: userId\n        call: users#get\n";
    let found = compile(APIS, tests);
    assert_eq!(codes(&found), [Code::V2215]);
    assert_eq!(&tests[found[0].primary.span.byte_range()], "userId");
    let other = tests.replace("- id: userId", "- id: fetched");
    assert_eq!(codes(&compile(APIS, &other)), []);
}

#[test]
fn a_save_that_hides_an_api_default_is_v4017() {
    let tests = concat!(
        "tests:\n  - id: reads\n    steps:\n      - call: users#get\n        save: {id: '${response.body.id}'}\n",
        "      - call: users#put\n",
    );
    let found = compile(APIS, tests);
    assert_eq!(codes(&found), [Code::V4017]);
    assert!(found[0].message.contains("`id`"), "{}", found[0].message);
    let own = tests.replace("      - call: users#put\n", "      - call: users#put\n        vars: {id: u9}\n");
    assert_eq!(codes(&compile(APIS, &own)), []);
    let renamed = tests.replace("save: {id:", "save: {madeId:");
    assert_eq!(codes(&compile(APIS, &renamed)), []);
}
