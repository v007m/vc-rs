use vc_diagnostics::{Code, Diagnostic};
use vc_model::{BodySpec, PluginBody};

use super::super::plugin_types::tests::{added, kv};
use crate::{Compiled, TypeState};

/// A config that lists plugin `acme`.
const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nvars: {ttl: 60}\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: acme\n    source: npm:@acme/vibranium-kv@1\n";

/// `apis` compiled with type `kv` from plugin `acme`, ready.
fn ready(apis: &str) -> Compiled {
    added(CONFIG, apis, kv(TypeState::Ready))
}

/// The diagnostics of `compiled` with `code`.
fn with(compiled: &Compiled, code: Code) -> Vec<Diagnostic> {
    compiled.diagnostics.iter().filter(|found| found.code == code).cloned().collect()
}

/// The text `found` underlines in `apis`.
fn underlined<'t>(apis: &'t str, found: &Diagnostic) -> &'t str {
    &apis[found.primary.span.byte_range()]
}

#[test]
fn a_block_that_breaks_its_schema_is_v2326_at_the_value_it_names() {
    let apis = "type: kv\nkv: {op: get}\napis:\n  - id: getUser\n    kv: {op: drop, ttl: soon}\n";
    let broken = with(&ready(apis), Code::V2326);
    let at: Vec<&str> = broken.iter().map(|found| underlined(apis, found)).collect();
    assert_eq!(at, ["drop", "soon"], "{broken:?}");
    assert!(
        broken[0].message.starts_with("the `kv` block does not fit plugin `acme`'s schema at `/op`: "),
        "{}",
        broken[0].message
    );
}

#[test]
fn a_key_the_schema_does_not_take_is_v2326_at_the_api_s_block_key() {
    let apis = "type: kv\napis:\n  - id: getUser\n    kv: {op: get, shard: 2}\n";
    let broken = with(&ready(apis), Code::V2326);
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert_eq!(underlined(apis, &broken[0]), "kv");
}

#[test]
fn a_missing_block_is_held_as_an_empty_one_and_reported_at_the_api() {
    let apis = "apis:\n  - id: getUser\n    type: kv\n";
    let broken = with(&ready(apis), Code::V2326);
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert_eq!(underlined(apis, &broken[0]), "type", "a required `op` is missing from the block it does not write");
}

#[test]
fn a_templated_value_and_all_under_it_are_left_to_the_run() {
    let apis = "type: kv\napis:\n  - id: getUser\n    kv:\n      op: '${vars.op}'\n      ttl: ${vars.ttl}\n      key: {$cel: '1 + 1'}\n";
    let compiled = ready(apis);
    assert_eq!(with(&compiled, Code::V2326), [], "{:?}", compiled.diagnostics);
}

#[test]
fn a_file_block_broken_for_every_api_is_reported_once() {
    let apis = "type: kv\nkv: {op: get, ttl: soon}\napis:\n  - id: getUser\n  - id: putUser\n    kv: {op: put}\n";
    let broken = with(&ready(apis), Code::V2326);
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert_eq!(underlined(apis, &broken[0]), "soon");
}

#[test]
fn a_secret_the_lock_does_not_grant_the_plugin_is_v2327_in_any_state() {
    let apis = "type: kv\napis:\n  - id: getUser\n    kv: {op: get, key: '${secret.KV_TOKEN}-${secret.DB_PASSWORD}'}\n";
    for state in [TypeState::Ready, TypeState::NotInstalled] {
        let refused = with(&added(CONFIG, apis, kv(state)), Code::V2327);
        let at: Vec<&str> = refused.iter().map(|found| underlined(apis, found)).collect();
        assert_eq!(at, ["${secret.DB_PASSWORD}"], "{refused:?}");
    }
}

#[test]
fn a_ready_type_builds_its_api_with_its_plugin_and_block() {
    let compiled = ready("type: kv\nkv: {op: get}\napis:\n  - id: getUser\n    kv: {key: a}\n");
    let program = compiled.program.unwrap();
    let api = program.apis.values().next().unwrap();
    let BodySpec::Plugin(PluginBody { plugin, type_name, .. }) = &api.body else { panic!("{:?}", api.body) };
    assert_eq!((plugin.as_str(), type_name.as_str()), ("acme", "kv"));
}
