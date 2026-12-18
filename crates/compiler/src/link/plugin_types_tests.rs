use vc_diagnostics::Code;

use crate::testing::{feed as compile, file};
use crate::{CompileInput, Compiled, PluginTypeInput, PluginTypes, TypeState};

const TESTS: &str = "tests:\n  - id: getsUser\n    call: feed#getUser\n";

/// The V2302s of the project and their messages.
fn unknown(apis: &str) -> Vec<String> {
    let compiled = compile(apis, TESTS);
    compiled.diagnostics.iter().filter(|found| found.code == Code::V2302).map(|found| found.message.clone()).collect()
}

#[test]
fn a_type_no_plugin_adds_is_v2302_on_the_file_and_on_an_api_and_its_block_is_no_unknown_key() {
    let apis = "type: kv\nkv: {namespace: users}\napis:\n  - id: getUser\n    kv: {op: get}\n";
    assert_eq!(unknown(apis), ["expected one of `http`, `graphql`, `sse`, `websocket`, `grpc`, `jsonrpc`, found `kv`"]);
    let compiled = compile(apis, TESTS);
    assert!(compiled.diagnostics.iter().all(|found| found.code != Code::V1004), "{:?}", compiled.diagnostics);
    let own = "baseUrl: http://x\napis:\n  - id: getUser\n    type: kv\n    kv: {op: get}\n    path: /x\n";
    assert_eq!(unknown(own).len(), 1);
}

#[test]
fn a_misspelt_built_in_type_keeps_its_fix_and_a_built_in_type_is_not_reported() {
    let apis = "baseUrl: http://x\ntype: grcp\napis:\n  - id: getUser\n    type: http\n    path: /x\n";
    let compiled = compile(apis, TESTS);
    let wrong: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2302).collect();
    assert_eq!(wrong.len(), 1, "{:?}", compiled.diagnostics);
    assert_eq!(wrong[0].fixes[0].edits[0].new_text, "grpc");
    assert_eq!(unknown("baseUrl: http://x\ntype: http\napis:\n  - id: getUser\n    path: /x\n"), Vec::<String>::new());
}

/// A config that lists plugin `acme`, which adds type `kv`.
const LISTED: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: acme\n    source: npm:@acme/vibranium-kv@1\n";
/// A config that lists no plugin.
const UNLISTED: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";

/// Type `kv` from plugin `acme`, in `state`, with a schema and secret `KV_TOKEN` granted.
pub(in crate::link) fn kv(state: TypeState) -> PluginTypes {
    let schema = serde_json::json!({
        "type": "object",
        "required": ["op"],
        "properties": {"op": {"enum": ["get", "put"]}, "ttl": {"type": "integer"}, "key": {"type": "string"}},
        "additionalProperties": false
    });
    let added =
        PluginTypeInput { plugin: "acme".into(), schema: Some(schema), state, secrets: vec!["KV_TOKEN".into()] };
    PluginTypes::from([("kv".to_owned(), added)])
}

/// The project of `config`, the `feed` api file `apis` and a test that calls `feed#getUser`,
/// compiled with the plugin types `types`.
pub(in crate::link) fn added(config: &str, apis: &str, types: PluginTypes) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/feed/feed.api.yaml", apis),
        file("services/feed/live.test.yaml", TESTS),
    ];
    crate::compile(CompileInput { files, plugin_types: types, ..CompileInput::default() })
}

/// The codes of `compiled`'s diagnostics.
pub(in crate::link) fn codes(compiled: &Compiled) -> Vec<Code> {
    compiled.diagnostics.iter().map(|found| found.code).collect()
}

#[test]
fn a_type_no_plugin_adds_and_no_built_in_is_close_to_says_to_add_its_plugin() {
    let compiled = compile("type: kv\napis:\n  - id: getUser\n", TESTS);
    let wrong = compiled.diagnostics.iter().find(|found| found.code == Code::V2302).unwrap();
    assert!(wrong.help.iter().any(|help| help == "a plugin type needs `vc plugin add <source>`"), "{wrong:?}");
    let close = compile("baseUrl: http://x\ntype: grcp\napis:\n  - id: getUser\n    path: /x\n", TESTS);
    let fixed = close.diagnostics.iter().find(|found| found.code == Code::V2302).unwrap();
    assert!(fixed.help.iter().all(|help| !help.contains("vc plugin add")), "{fixed:?}");
}

#[test]
fn a_type_a_plugin_adds_is_no_v2302_and_a_close_miss_of_it_is_fixed_to_it() {
    let apis = "type: kv\nkv: {op: get}\napis:\n  - id: getUser\n";
    let compiled = added(LISTED, apis, kv(TypeState::Ready));
    assert_eq!(codes(&compiled), Vec::<Code>::new(), "{:?}", compiled.diagnostics);
    assert!(compiled.program.is_some());
    let typo = added(LISTED, "type: kvv\napis:\n  - id: getUser\n", kv(TypeState::Ready));
    let wrong = typo.diagnostics.iter().find(|found| found.code == Code::V2302).unwrap();
    assert_eq!(wrong.fixes[0].edits[0].new_text, "kv");
}

#[test]
fn an_api_of_a_type_a_plugin_adds_takes_no_http_key() {
    let apis = "type: kv\napis:\n  - id: getUser\n    path: /x\n    method: POST\n    headers: {a: b}\n    body: {a: 1}\n    kv: {op: get}\n";
    let compiled = added(LISTED, apis, kv(TypeState::Ready));
    let refused: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2213).collect();
    assert_eq!(refused.len(), 4, "{:?}", compiled.diagnostics);
    assert!(refused.iter().all(|found| found.message.contains("a plugin")), "{refused:?}");
}

#[test]
fn a_type_whose_plugin_cannot_run_and_is_not_listed_is_v5120_at_the_type() {
    let apis = "type: kv\nkv: {op: nope}\napis:\n  - id: getUser\n";
    let unlisted = added(UNLISTED, apis, kv(TypeState::NotInstalled));
    let warned: Vec<_> = unlisted.diagnostics.iter().filter(|found| found.code == Code::V5120).collect();
    assert_eq!(warned.len(), 1, "{:?}", unlisted.diagnostics);
    assert!(warned[0].message.ends_with("not installed"), "{}", warned[0].message);
    assert!(!codes(&unlisted).contains(&Code::V2326), "an unusable plugin's schema is not held");
    let listed = added(LISTED, apis, kv(TypeState::NotAllowed("not approved in vibranium.lock".into())));
    assert!(!codes(&listed).contains(&Code::V5120), "the engine warns at the config's item");
    let ready = added(UNLISTED, "type: kv\nkv: {op: get}\napis:\n  - id: getUser\n", kv(TypeState::Ready));
    assert!(!codes(&ready).contains(&Code::V5120));
}
