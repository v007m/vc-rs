use std::collections::BTreeSet;

use vc_diagnostics::Code;
use vc_model::{ContentHash, HookRef, SourceFile, SourcePath};

use crate::{CompileInput, Compiled};

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";
const CONFIG_REDACT: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\nredact:\n  rules:\n    - function: callback:cb9\n";
const API: &str = "services/users/users.api.yaml";
const TEST: &str = "services/users/crud.test.yaml";
const APIS: &str = "\
baseUrl: http://x
beforeRequest:
  - function: callback:cb3
apis:
  - id: get
    path: /users/1
    afterResponse:
      - function: callback:cb4
";
const TESTS: &str = "\
tests:
  - id: getsUser
    name: Gets a user
    before:
      - function: callback:cb1
    call: users#get
    expect:
      custom:
        - function: callback:cb2
";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// The config, the users apis and tests, with `overlay` the files an SDK sent.
fn compile((config, apis, tests): (&str, &str, &str), overlay: &[&str]) -> Compiled {
    let files = vec![file("vibranium.config.yaml", config), file(API, apis), file(TEST, tests)];
    let callback_files: BTreeSet<SourcePath> = overlay.iter().map(|path| SourcePath::new(path).unwrap()).collect();
    crate::compile(CompileInput { files, callback_files, ..CompileInput::default() })
}

fn lines(compiled: &Compiled) -> Vec<(String, u32)> {
    let found = compiled.diagnostics.iter().filter(|found| found.code == Code::V2325);
    let path =
        |found: &vc_diagnostics::Diagnostic| compiled.files.get(found.primary.span.file).unwrap().path.to_string();
    let mut lines: Vec<_> = found.map(|found| (path(found), found.primary.span.start.line)).collect();
    lines.sort();
    lines
}

#[test]
fn callbacks_in_an_sdk_overlay_compile_and_are_kept_as_written() {
    let compiled = compile((CONFIG, APIS, TESTS), &[API, TEST]);
    assert!(!compiled.diagnostics.has_errors(), "{:?}", compiled.diagnostics);
    let program = format!("{:?}", compiled.program.unwrap());
    for id in ["cb1", "cb2", "cb3", "cb4"] {
        assert!(program.contains(&format!("{:?}", HookRef::callback(id).to_string())), "{id} kept");
    }
}

#[test]
fn callbacks_in_files_on_disk_are_v2325_at_each() {
    let compiled = compile((CONFIG, APIS, TESTS), &[TEST]);
    assert_eq!(lines(&compiled), [(API.to_owned(), 3), (API.to_owned(), 8)]);
    let compiled = compile((CONFIG, APIS, TESTS), &[]);
    assert_eq!(lines(&compiled).len(), 4);
    let first = compiled.diagnostics.iter().find(|found| found.code == Code::V2325).unwrap();
    assert!(first.message.contains("outside an SDK overlay"), "{}", first.message);
    assert!(compiled.program.is_none());
}

#[test]
fn a_callback_with_a_bad_id_is_v2325_even_in_an_overlay() {
    let tests = TESTS.replace("callback:cb1", "\"callback:../cb 1\"");
    let compiled = compile((CONFIG, APIS, &tests), &[API, TEST]);
    assert_eq!(lines(&compiled), [(TEST.to_owned(), 5)]);
    let found = compiled.diagnostics.iter().find(|found| found.code == Code::V2325).unwrap();
    assert!(!found.message.contains("../cb 1"), "the id is not echoed: {}", found.message);
}

#[test]
fn a_redact_rule_or_the_config_never_holds_a_callback() {
    let config = "vibranium.config.yaml";
    let compiled = compile((CONFIG_REDACT, APIS, TESTS), &[config, API, TEST]);
    assert_eq!(lines(&compiled), [(config.to_owned(), 8)]);
    let found = compiled.diagnostics.iter().find(|found| found.code == Code::V2325).unwrap();
    assert!(found.message.contains("redact rule"), "{}", found.message);
}
