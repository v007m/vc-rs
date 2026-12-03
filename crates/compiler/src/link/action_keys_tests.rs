//! The request keys of a `test:` action are V2213 (D270, D851): the reused test runs as written.

use vc_diagnostics::Code;

use crate::testing::feed;

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: get\n    path: /users/1\n";

/// A test file whose `usesIt` reuses `makes` with `keys` on its `test:` step.
fn reusing(keys: &str) -> String {
    format!(
        "tests:\n  - id: makes\n    reuseOnly: true\n    call: feed#get\n  - id: usesIt\n    steps:\n      - test: \
         feed.live#makes\n{keys}"
    )
}

fn codes(tests: &str) -> Vec<(Code, String)> {
    let compiled = feed(APIS, tests);
    compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect()
}

#[test]
fn each_request_key_family_on_a_test_action_is_v2213_without_a_fix() {
    let families = [
        "headers: {X-A: b}",
        "expect: {status: 200}",
        "auth: none",
        "query: {a: b}",
        "body: {a: 1}",
        "poll: {until: {status: 200}, every: 1s, timeout: 5s}",
        "exchange: [{send: {a: 1}}]",
    ];
    for family in families {
        let key = family.split(':').next().unwrap();
        let tests = reusing(&format!("        {family}\n"));
        let message = format!("`{key}` does not apply to a `test:` action");
        assert_eq!(codes(&tests), [(Code::V2213, message)], "{family}");
        let compiled = feed(APIS, &tests);
        let found = compiled.diagnostics.iter().next().unwrap();
        assert!(found.fixes.is_empty() && found.help[0].contains("set it in the reused test"), "{family}");
    }
}

#[test]
fn the_keys_a_test_action_takes_check_clean() {
    let keys =
        "        id: made\n        vars: {a: 1}\n        retry: 2\n        timeout: 5s\n        cleanup: false\n";
    assert_eq!(codes(&reusing(keys)), []);
}

#[test]
fn a_call_step_keeps_its_request_keys() {
    let tests = "tests:\n  - id: usesIt\n    steps:\n      - call: feed#get\n        headers: {X-A: b}\n        expect: {status: 200}\n";
    assert_eq!(codes(tests), []);
}
