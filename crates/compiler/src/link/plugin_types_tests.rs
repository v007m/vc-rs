use vc_diagnostics::Code;

use crate::testing::feed as compile;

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
