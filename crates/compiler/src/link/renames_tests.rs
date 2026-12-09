//! V1019 for the renames made outside the migration pass (pipes, fakes, the file `id:` and a step
//! read without `step.`),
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
    compile_with(CONFIG, (apis, tests))
}

fn compile_with(config: &str, (apis, tests): (&str, &str)) -> Vec<Diagnostic> {
    let files =
        vec![file("vibranium.config.yaml", config), file("services/users/users.api.yaml", apis), file(TESTS, tests)];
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
        assert!(found[0].message.contains(new) && !found[0].help[0].contains("(D"), "{:?}", found[0]);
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

const GENERATORS: &str = "generators:\n  - id: teamName\n    fake: \"string.fromRegExp('[A-Z]{3}')\"\n";

#[test]
fn a_named_generator_read_as_fake_is_fixed_to_generator_in_each_scalar_style() {
    let config = format!("{CONFIG}{GENERATORS}");
    let cases = [
        ("${fake.teamName}", "${generator.teamName}"),
        ("'${fake.teamName | upper}'", "'${generator.teamName | upper}'"),
        ("\"${fake.teamName}\"", "\"${generator.teamName}\""),
    ];
    for (old, new) in cases {
        let tests = with_var(old);
        let found = compile_with(&config, (APIS, &tests));
        let moved: Vec<_> = found.iter().filter(|found| found.code == Code::V1019).collect();
        assert_eq!(moved.len(), 1, "{old}: {:?}", codes(&found));
        assert!(!moved[0].help[0].contains("(D") && moved[0].fixes[0].certain, "{:?}", moved[0]);
        assert_eq!(&tests[moved[0].fixes[0].edits[0].range.clone()], "fake");
        let after = fixed(&tests, &found);
        assert_eq!(after, with_var(new));
        assert!(compile_with(&config, (APIS, &after)).is_empty(), "{after}");
    }
}

#[test]
fn a_generator_read_is_checked_against_the_named_generators() {
    let config = format!("{CONFIG}{GENERATORS}");
    let found = compile_with(&config, (APIS, &with_var("${generator.teamNam}")));
    let [unknown] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((unknown.code, unknown.message.as_str()), (Code::V2002, "`generator.teamNam` is not a named generator"));
    assert_eq!(unknown.fixes[0].edits[0].new_text, "teamName");
    let none = compile(APIS, &with_var("${generator.teamName}"));
    assert_eq!(codes(&none), [Code::V2002], "a project without generators names none");
    let piped = compile_with(&config, (APIS, &with_var("${generator.teamName | upper}")));
    assert!(piped.is_empty(), "{piped:?}");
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
    assert!(compile(APIS, &after).iter().all(|found| found.code != Code::V1019));
}

#[test]
fn a_file_id_that_does_not_match_is_v1019_with_the_same_fix() {
    let tests = "tests:\n  - id: reads\n    call: users#get\nid: other.crud\n";
    let found = compile(APIS, tests);
    assert_eq!(codes(&found), [Code::V1019]);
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
fn a_step_id_equal_to_a_profile_var_or_an_example_column_is_v2215() {
    let config = CONFIG.replace("    default: true\n", "    default: true\n    vars: {userId: u1}\n");
    let step = "    steps:\n      - id: userId\n        call: users#get\n";
    let found = compile_with(&config, (APIS, &format!("tests:\n  - id: reads\n{step}")));
    assert_eq!(codes(&found), [Code::V2215], "a var only one profile sets: {found:?}");
    let column = format!("tests:\n  - id: reads\n    examples: [{{userId: 1}}]\n{step}");
    let found = compile(APIS, &column);
    assert!(codes(&found).contains(&Code::V2215), "an example column: {found:?}");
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

/// A test whose second step reads `read`, written as `a`'s value.
fn reading(read: &str) -> String {
    format!(
        "tests:\n  - id: reads\n    steps:\n      - id: first\n        call: users#get\n      - call: users#put\n        vars:\n          id: {read}\n"
    )
}

#[test]
fn a_bare_step_read_is_fixed_in_each_scalar_style() {
    let cases = [
        ("${first.body.id}", "${step.first.body.id}"),
        ("'${first.body.id}'", "'${step.first.body.id}'"),
        ("\"${first.body.id}\"", "\"${step.first.body.id}\""),
        ("'a ${ first.body.id } b'", "'a ${ step.first.body.id } b'"),
    ];
    for (old, new) in cases {
        assert_fixes(&reading(old), Code::V1019, &reading(new));
    }
    let block = "|-\n            ${first.body.id}";
    let found = compile(APIS, &reading(block));
    assert!(codes(&found).contains(&Code::V1019), "{:?}", codes(&found));
    assert!(found.iter().all(|found| found.fixes.is_empty()), "a block scalar maps to the whole scalar, so no edit");
}

#[test]
fn the_step_root_checks_clean_and_a_bare_unknown_root_is_still_v2105() {
    assert_eq!(codes(&compile(APIS, &reading("${step.first.body.id}"))), []);
    let found = compile(APIS, &reading("${nope.body.id}"));
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(found[0].message, "`nope` is not a root or a step ID");
}

#[test]
fn a_bare_step_read_in_cel_is_fixed_and_the_step_root_reads_in_cel() {
    let cel = |read: &str| reading(&format!("{{$cel: \"{read}\"}}"));
    assert_eq!(codes(&compile(APIS, &cel("step.first.body.id"))), []);
    assert_fixes(&cel("first.body.id"), Code::V1019, &cel("step.first.body.id"));
}

#[test]
fn an_action_id_that_is_not_a_root_word_compiles_and_so_does_one_that_is() {
    for id in ["var2", "var", "response", "item"] {
        let tests = format!(
            "tests:\n  - id: reads\n    steps:\n      - id: {id}\n        call: users#get\n      - call: users#put\n        vars:\n          id: ${{step.{id}.body.id}}\n"
        );
        assert_eq!(codes(&compile(APIS, &tests)), [], "{id}");
    }
}

/// `file.item` for an item that exists is the `file#item` written wrong: a certain fix whichever
/// file the item is in, not only a close-ID guess.
#[test]
fn a_dotted_reference_to_an_item_is_a_certain_fix_to_the_hash_form() {
    let tests = concat!(
        "tests:\n  - id: a\n    call: users.get\n  - id: b\n    steps:\n      - call: users.put\n",
        "      - test: users.crud.a\n  - id: c\n    call: users.nope\n",
    );
    let found = compile(APIS, tests);
    assert_eq!(found.iter().filter(|found| found.code == Code::V2003).count(), 4, "{found:?}");
    let text = fixed(tests, &found);
    assert!(text.contains("call: users#get") && text.contains("call: users#put"), "{text}");
    assert!(text.contains("test: users.crud#a") && text.contains("call: users.nope"), "{text}");
    let left = compile(APIS, &text);
    assert_eq!(left.iter().filter(|found| found.code == Code::V2003).count(), 1, "{left:?}");
}

#[test]
fn an_unknown_response_part_is_v2105_with_the_close_part() {
    let tests = concat!(
        "tests:\n  - id: reads\n    call: users#get\n    expect: {status: 200}\n",
        "    save: {x: '${response.bdy.id}'}\n",
    );
    let found = compile(APIS, tests);
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(&tests[found[0].primary.span.byte_range()], "bdy");
    let [fix] = found[0].fixes.as_slice() else { panic!("{:?}", found[0].fixes) };
    assert!(!fix.certain, "a near part is a suggestion (D952)");
    assert_eq!(fix.edits[0].new_text, "body");
    assert_eq!(fixed(tests, &found), tests, "--fix leaves it");
    let cel = tests.replace("'${response.bdy.id}'", "{$cel: 'response.bdy.id'}");
    let found = compile(APIS, &cel);
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(fixed(&cel, &found), cel, "--fix leaves it");
}

#[test]
fn response_under_a_step_gets_a_drop_fix() {
    let wrong = reading("${step.first.response.body.id}");
    let found = compile(APIS, &wrong);
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(fixed(&wrong, &found), reading("${step.first.body.id}"));
    let bad = reading("${step.first.bdy.id}");
    assert_eq!(fixed(&bad, &compile(APIS, &bad)), bad, "a near part is a suggestion (D952)");
    let cel = reading("{$cel: 'step.first.response.body.id'}");
    assert_eq!(fixed(&cel, &compile(APIS, &cel)), reading("{$cel: 'step.first.body.id'}"));
    for part in ["status", "headers.etag", "messages[0].data", "statusMessage", "trailers.x", "exchange[0]"] {
        assert_eq!(codes(&compile(APIS, &reading(&format!("${{step.first.{part}}}")))), [], "{part}");
    }
}

#[test]
fn steps_gets_a_certain_step_fix() {
    let tests = reading("${steps.first.body.id}");
    let found = compile(APIS, &tests);
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(fixed(&tests, &found), reading("${step.first.body.id}"), "{:?}", found[0]);
}

#[test]
fn a_bare_var_in_scope_gets_a_var_fix() {
    let tests = "tests:\n  - id: reads\n    vars: {userId: u1}\n    call: users#put\n    save: {x: '${userId}'}\n";
    let found = compile(APIS, tests);
    assert_eq!(codes(&found), [Code::V2105]);
    let [fix] = found[0].fixes.as_slice() else { panic!("{:?}", found[0].fixes) };
    assert!(!fix.certain, "a bare word is a guess");
    assert_eq!(fix.edits[0].new_text, "var.userId");
    assert_eq!(fixed(tests, &found), tests, "--fix applies only the certain ones");
    let other = tests.replace("${userId}", "${nobody}");
    assert!(compile(APIS, &other)[0].fixes.is_empty(), "not a var, so no guess");
}

#[test]
fn a_wrong_step_id_lists_only_step_ids() {
    let found = compile(APIS, &reading("${step.nope.body.id}"));
    assert_eq!(codes(&found), [Code::V2105]);
    assert_eq!(found[0].message, "`step.nope` is not the ID of a step");
    assert!(found[0].help.iter().all(|help| !help.contains("var, env")), "{:?}", found[0].help);
    assert_eq!(found[0].notes, ["ran earlier here: first"]);
    let bare = compile(APIS, &reading("${nope.body.id}"));
    assert!(bare[0].help.iter().any(|help| help.contains("start it with a root")));
    assert!(bare[0].help.iter().all(|help| !help.contains("field")), "{:?}", bare[0].help);
}
