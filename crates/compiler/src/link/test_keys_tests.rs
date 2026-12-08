//! The test and action keys of the spec review's P2 (D862 to D868, D886): each old spelling is
//! V1019 with a certain fix whose result checks clean, the new ones compile, and `repeat` with
//! `forEach` is V2214.

use vc_diagnostics::{Category, Code, Diagnostic, TextEdit};
use vc_model::{SourceFile, SourceFileId};
use vc_parser::{Document, Syntax};

use crate::CompileInput;
use crate::testing::file;

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n  - id: eu\n";
const APIS: &str = "apis:\n  - id: get\n    path: /users/1\n  - id: put\n    method: PUT\n    path: /users/1\n";
const TESTS: &str = "services/users/crud.test.yaml";
const API_FILE: &str = "services/users/users.api.yaml";

fn project(apis: &str, tests: &str) -> Vec<SourceFile> {
    vec![file("vibranium.config.yaml", CONFIG), file(API_FILE, apis), file(TESTS, tests)]
}

fn compile(files: Vec<SourceFile>) -> Vec<Diagnostic> {
    crate::compile(CompileInput { files, ..CompileInput::default() }).diagnostics.iter().cloned().collect()
}

fn codes(found: &[Diagnostic]) -> Vec<Code> {
    found.iter().map(|found| found.code).collect()
}

/// `text` with every certain fix of `found` applied, as `vc check --fix` does; only one file of
/// a case has any.
fn fixed(text: &str, found: &[Diagnostic]) -> String {
    let edits: Vec<TextEdit> = found
        .iter()
        .flat_map(|found| found.fixes.iter().filter(|fix| fix.certain))
        .flat_map(|fix| fix.edits.clone())
        .collect();
    let file = edits.first().map_or(SourceFileId::new(0), |edit| edit.file);
    let document = Document::parse(file, Syntax::Yaml, text).unwrap();
    document.apply(&edits).unwrap().text().to_owned()
}

/// Whether `found` holds a problem the file's own text should not have after `--fix`.
fn clean(found: &[Diagnostic]) -> bool {
    !found.iter().any(|found| found.code == Code::V1019 || found.code.category() == Category::Syntax)
}

/// The test file `old` is V1019, `--fix` writes `new`, and `new` checks clean.
fn migrates(old: &str, new: &str) {
    let found = compile(project(APIS, old));
    assert!(codes(&found).contains(&Code::V1019), "{old}: {found:?}");
    assert_eq!(fixed(old, &found), new, "{old}");
    let again = compile(project(APIS, new));
    assert!(clean(&again), "{new}: {again:?}");
}

fn test(keys: &str) -> String {
    format!("tests:\n  - id: reads\n    call: users#get\n{keys}")
}

fn steps(keys: &str) -> String {
    format!("tests:\n  - id: reads\n    steps:\n      - call: users#get\n{keys}")
}

#[test]
fn retry_attempts_is_max_on_a_test_and_on_a_step() {
    migrates(&test("    retry: {attempts: 2, delay: 1s}\n"), &test("    retry: {max: 2, delay: 1s}\n"));
    migrates(&steps("        retry:\n          attempts: 1\n"), &steps("        retry:\n          max: 1\n"));
}

#[test]
fn retry_takes_a_number_as_its_shorthand() {
    for text in [test("    retry: 2\n"), steps("        retry: 3\n"), test("    retry: {max: 2}\n")] {
        let found = compile(project(APIS, &text));
        assert_eq!(codes(&found), [], "{text}");
    }
}

#[test]
fn http_retry_attempts_is_v1019_to_max_certain() {
    let old = "apis:\n  - id: get\n    path: /users/1\n    http:\n      retry: {attempts: 2, on: [connect]}\n";
    let found = compile(project(old, "tests: []\n"));
    assert_eq!(codes(&found), [Code::V1019], "{found:?}");
    assert_eq!(fixed(old, &found), old.replace("attempts", "max"));
    assert_eq!(codes(&compile(project(&old.replace("attempts", "max"), "tests: []\n"))), []);
}

#[test]
fn http_retry_short_form_is_max() {
    let api = "apis:\n  - id: get\n    path: /users/1\n    http: {retry: 3}\n";
    assert_eq!(codes(&compile(project(api, "tests: []\n"))), []);
    let program =
        crate::compile(CompileInput { files: project(api, "tests: []\n"), ..CompileInput::default() }).program;
    let retry = program.unwrap().apis.values().next().unwrap().http_retry.clone().unwrap();
    assert_eq!(retry.attempts, 3);
}

#[test]
fn http_retry_backoff_base_is_delay_and_on_takes_status_classes() {
    let old = "apis:\n  - id: get\n    path: /users/1\n    http:\n      retry: {max: 2, on: [connect, 5xx], backoff: {base: 50ms}}\n";
    let new = old.replace("base: 50ms", "delay: 50ms");
    let found = compile(project(old, "tests: []\n"));
    assert_eq!(codes(&found), [Code::V1019], "{found:?}");
    assert_eq!(fixed(old, &found), new);
    assert_eq!(codes(&compile(project(&new, "tests: []\n"))), []);
    let word = old.replace("5xx", "6xx");
    assert!(codes(&compile(project(&word, "tests: []\n"))).contains(&Code::V2302));
}

#[test]
fn keep_is_cleanup_false_and_standalone_is_reuse_only() {
    migrates(&steps("        keep: true\n"), &steps("        cleanup: false\n"));
    migrates(&test("    standalone: false\n"), &test("    reuseOnly: true\n"));
    migrates(&test("    standalone: true\n"), &test(""));
}

#[test]
fn provides_is_saves_on_a_function_or_test_action_and_not_on_a_call() {
    let reused = "tests:\n  - id: makes\n    reuseOnly: true\n    call: users#get\n  - id: reuses\n    steps:\n      - test: makes\n";
    migrates(&format!("{reused}        provides: [a]\n"), &format!("{reused}        saves: [a]\n"));
    let found = compile(project(APIS, &steps("        saves: [a]\n")));
    assert_eq!(codes(&found), [Code::V1004], "{found:?}");
    assert!(found[0].message.contains("`saves`"), "{}", found[0].message);
}

#[test]
fn a_cache_is_a_duration_or_for_and_verify() {
    let shared = "beforeAll:\n  - id: made\n    call: users#get\n";
    let old = format!("{shared}    cache: {{for: 1h, check: {{call: users#put}}}}\n");
    let new = format!("{shared}    cache: {{for: 1h, verify: {{call: users#put}}}}\n");
    let tail = "tests:\n  - id: reads\n    call: users#get\n";
    migrates(&format!("{old}{tail}"), &format!("{new}{tail}"));
    let short = format!("{shared}    cache: 12h\n{tail}");
    assert_eq!(codes(&compile(project(APIS, &short))), []);
}

#[test]
fn auth_use_and_profile_name_what_they_reference() {
    migrates(&test("    auth: {id: shop, vars: {a: 1}}\n"), &test("    auth: {use: shop, vars: {a: 1}}\n"));
    let old = "profiles:\n  - id: eu\n    vars: {a: 1}\n";
    migrates(&format!("{old}{}", test("")), &format!("{}{}", old.replace("- id:", "- profile:"), test("")));
}

#[test]
fn an_allow_failure_with_no_reason_is_v3105_and_a_reason_is_kept() {
    let found = compile(project(APIS, &test("    allowFailure: true\n")));
    assert_eq!(codes(&found), [Code::V3105], "{found:?}");
    let reasoned = compile(project(APIS, &test("    allowFailure: flaky upstream\n")));
    assert_eq!(codes(&reasoned), []);
    let skipped = compile(project(APIS, &test("    skip: {reason: down, until: 2099-01-01}\n")));
    assert_eq!(codes(&skipped), []);
}

#[test]
fn repeat_with_for_each_is_v2214_on_an_action_and_a_test() {
    let action = steps("        repeat: 2\n        forEach: [1, 2]\n");
    let found = compile(project(APIS, &action));
    assert_eq!(codes(&found), [Code::V2214], "{found:?}");
    assert_eq!(found[0].primary.span.start.line, 6);
    let one = steps("        forEach: [1, 2]\n");
    assert_eq!(codes(&compile(project(APIS, &one))), []);
    let both = test("    repeat: 2\n    forEach: [1, 2]\n");
    assert!(codes(&compile(project(APIS, &both))).contains(&Code::V2214));
}
