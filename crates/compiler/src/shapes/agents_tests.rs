//! The old agents policy (D849): `run` and `writeDefinitions` words, and `call` with `approve`
//! lists, read as the policy by effect, reported as V1019, and the fix gives a file with none.

use vc_diagnostics::{Code, Diagnostic, TextEdit};
use vc_model::{FileKind, SourceFileId};
use vc_parser::{Document, Syntax};

use crate::shapes::migrated_tests::migrated;
use crate::{shape_check, shapes};

const HEAD: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n    agents:\n";

/// `agents` as one flow map line in a profile.
fn inline(agents: &str) -> String {
    format!("syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n    agents: {agents}\n")
}

fn old(text: &str) -> Vec<Diagnostic> {
    migrated(FileKind::Config, text).1.into_iter().collect()
}

/// `text` with the fixes applied, whether certain or not, and what is left to report afterwards.
fn fixed(text: &str) -> (String, Vec<Code>) {
    let found = old(text);
    let mut edits: Vec<TextEdit> = Vec::new();
    for edit in found.iter().flat_map(|d| d.fixes[0].edits.clone()) {
        if !edits.contains(&edit) {
            edits.push(edit);
        }
    }
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, text).unwrap();
    let text = document.apply(&edits).unwrap().text().to_owned();
    let (root, again) = migrated(FileKind::Config, &text);
    let walk = shape_check::check(&root, shapes::root(FileKind::Config));
    let left = again.iter().map(|d| d.code).chain(walk.diagnostics.iter().map(|d| d.code));
    (text, left.collect())
}

fn certain(text: &str) -> bool {
    let found = old(text);
    assert!(found.iter().all(|d| d.code == Code::V1019 && !d.fixes.is_empty()), "{found:?}");
    found.iter().all(|d| d.fixes[0].certain)
}

#[test]
fn run_true_and_write_definitions_ask_get_their_fixes() {
    let text = inline("{run: true, writeDefinitions: ask}");
    assert!(certain(&text));
    let (fixed, left) = fixed(&text);
    assert!(left.is_empty(), "{left:?}\n{fixed}");
    assert!(fixed.contains("agents: {run: allow, write: ask}"), "{fixed}");
}

#[test]
fn false_and_true_are_deny_and_allow() {
    let (text, left) = fixed(&inline("{run: false, writeDefinitions: true}"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("run: deny") && text.contains("write: allow"), "{text}");
    let (text, left) = fixed(&inline("{writeDefinitions: false}"));
    assert!(left.is_empty() && text.contains("write: deny"), "{left:?}\n{text}");
}

#[test]
fn the_new_words_are_not_old() {
    let new = inline("{run: allow, write: ask, call: {read: allow, change: ask, delete: deny}}");
    assert_eq!(old(&new).len(), 0);
}

#[test]
fn a_call_list_and_an_approve_list_that_split_by_effect_get_a_certain_fix() {
    let text = inline("{run: true, call: [GET], approve: [POST, PUT, PATCH, DELETE]}");
    assert!(certain(&text));
    let (fixed, left) = fixed(&text);
    assert!(left.is_empty(), "{left:?}\n{fixed}");
    assert!(fixed.contains("call: {read: allow, change: ask, delete: ask}"), "{fixed}");
    assert!(!fixed.contains("approve") && fixed.contains("run: allow"), "{fixed}");
}

#[test]
fn every_method_of_an_effect_in_call_allows_it_and_none_in_either_denies_it() {
    let (text, left) = fixed(&inline("{call: [GET, HEAD, OPTIONS, DELETE]}"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("call: {read: allow, delete: allow}"), "{text}");
}

#[test]
fn a_split_effect_gets_a_suggested_fix_with_the_most_restrictive_value() {
    let both = inline("{call: [GET, POST], approve: [PUT, PATCH, DELETE]}");
    assert!(!certain(&both));
    let (text, left) = fixed(&both);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("call: {read: allow, change: ask, delete: ask}"), "{text}");
    let left_out = inline("{call: [GET, POST]}");
    assert!(!certain(&left_out));
    let (text, _) = fixed(&left_out);
    assert!(text.contains("call: {read: allow, change: deny}"), "{text}");
}

#[test]
fn an_approve_list_alone_is_a_call_map() {
    let (text, left) = fixed(&inline("{approve: [POST, PUT, PATCH]}"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("call: {change: ask}") && !text.contains("approve"), "{text}");
}

#[test]
fn block_lists_are_rewritten_and_the_approve_lines_removed() {
    let text = format!(
        "{HEAD}      run: true\n      call: [GET]\n      approve: [POST, PUT, PATCH, DELETE]\n      writeDefinitions: ask\n"
    );
    let (fixed, left) = fixed(&text);
    assert!(left.is_empty(), "{left:?}\n{fixed}");
    assert_eq!(
        fixed,
        format!("{HEAD}      run: allow\n      call: {{read: allow, change: ask, delete: ask}}\n      write: ask\n")
    );
}

#[test]
fn a_call_list_with_an_unknown_method_is_left_for_the_shape_check() {
    assert_eq!(old(&inline("{call: [GET, FETCH]}")).len(), 0);
}

#[test]
fn json_reads_the_old_shape_without_a_fix() {
    let text = r#"{"syntaxVersion": 2, "profiles": [{"id": "dev", "default": true, "agents": {"run": true, "call": ["GET"], "approve": ["POST", "PUT", "PATCH"]}}]}"#;
    let (root, found) = crate::shapes::migrated_tests::migrated_as(Syntax::Json, FileKind::Config, text);
    assert!(found.iter().all(|d| d.code == Code::V1019 && d.fixes.is_empty()), "{found:?}");
    let agents = root.get("profiles").unwrap().items()[0].get("agents").unwrap().clone();
    assert_eq!(agents.get("run").and_then(|run| run.as_str()), Some("allow"));
    let call = agents.get("call").unwrap();
    assert_eq!(call.get("read").and_then(|read| read.as_str()), Some("allow"));
    assert_eq!(call.get("change").and_then(|change| change.as_str()), Some("ask"));
}
