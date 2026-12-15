//! The keys that do not apply to a `test:`, `command:` or `script:` action are V2213 (D270, D851, D937).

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

/// A test file whose one step is `action`, a `command:` or `script:` action with `keys`.
fn running(action: &str, keys: &str) -> String {
    format!("tests:\n  - id: runsIt\n    steps:\n      - {action}\n{keys}")
}

fn messages(tests: &str) -> Vec<String> {
    codes(tests)
        .into_iter()
        .map(|(code, message)| format!("{} {message}", if code == Code::V2213 { "V2213" } else { "other" }))
        .collect()
}

#[test]
fn save_on_a_test_action_is_v2213_with_saves_help() {
    let tests = reusing("        save: {id: '${response.body.id}'}\n");
    let compiled = feed(APIS, &tests);
    let found = compiled.diagnostics.iter().find(|found| found.code == Code::V2213).unwrap();
    assert_eq!(found.message, "`save` does not apply to a `test:` action");
    assert_eq!(found.help[0], "a `test:` action declares what it saves with `saves:`");
    assert_eq!(found.fixes.len(), 0);
}

#[test]
fn request_keys_on_a_command_are_v2213() {
    let keys = "        headers: {X-A: b}\n        poll: {until: {status: 200}, every: 1s, timeout: 5s}\n        query: {a: b}\n        cleanup: false\n        cache: 1h\n        saves: [a]\n";
    let found = messages(&running("command: echo hi", keys));
    for key in ["headers", "poll", "query", "cleanup", "cache", "saves"] {
        let want = format!("V2213 `{key}` does not apply to a `command:` action");
        assert!(found.contains(&want), "{key}: {found:?}");
    }
    assert_eq!(found.len(), 6, "{found:?}");
}

#[test]
fn a_command_checks_and_saves_its_result() {
    let keys = "        expect:\n          exitCode: 0\n          stdout: {$contains: ok}\n          stderr: ''\n          cel: {quiet: command.stderr == ''}\n        save: {out: '${command.stdout | trim}'}\n";
    assert_eq!(messages(&running("command: echo ok", keys)), Vec::<String>::new());
}

#[test]
fn a_response_check_on_a_command_is_v2213() {
    let keys = "        expect:\n          status: 200\n          body: {match: {a: 1}}\n          custom: [{script: ../../hooks/a.ts#check}]\n          replace: true\n";
    let found = messages(&running("command: echo hi", keys));
    let want = ["status", "body", "custom", "replace"]
        .map(|key| format!("V2213 `expect.{key}` does not apply to a `command:` action"));
    assert_eq!(found, want, "{found:?}");
}

#[test]
fn request_keys_cleanup_and_cache_on_a_function_are_v2213() {
    let keys = "        body: {a: 1}\n        cleanup: false\n        cache: 1h\n";
    let found = messages(&running("script: ../../hooks/a.ts#run", keys));
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|found| found.contains("does not apply to a `script:` action")), "{found:?}");
}

#[test]
fn retry_on_a_function_is_accepted() {
    let keys = "        id: made\n        retry: 2\n        timeout: 5s\n        vars: {a: 1}\n";
    assert_eq!(messages(&running("script: ../../hooks/a.ts#run", keys)), Vec::<String>::new());
    assert_eq!(messages(&running("command: echo hi", "        retry: 2\n")), Vec::<String>::new());
}

#[test]
fn saves_on_a_function_is_accepted() {
    let keys = "        id: made\n        saves: [token]\n";
    assert_eq!(messages(&running("script: ../../hooks/a.ts#run", keys)), Vec::<String>::new());
}

#[test]
fn a_command_reads_command_for_response_and_a_call_reads_response_only() {
    let keys = "        save: {a: '${response.body}'}\n        expect: {cel: {ok: response.status == 200}}\n";
    let found = codes(&running("command: echo hi", keys));
    assert_eq!(found.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V2105, Code::V2105], "{found:?}");
    let tests = "tests:\n  - id: usesIt\n    steps:\n      - call: feed#get\n        save: {a: '${command.stdout}'}\n";
    assert_eq!(codes(tests).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V2105]);
    let beside = "        vars: {a: '${command.stdout}'}\n";
    assert_eq!(
        codes(&running("command: echo hi", beside)).iter().map(|(code, _)| *code).collect::<Vec<_>>(),
        [Code::V2105]
    );
}

/// A background command that waits for `log: up`.
const SERVING: &str = "command: {run: ./serve, background: {ready: {log: up}}}";

#[test]
fn a_background_command_refuses_checks_saves_and_loops() {
    let keys = "        expect: {exitCode: 0}\n        save: {out: '${command.stdout}'}\n        repeat: 2\n        retry: 1\n        poll: {until: {status: 200}, every: 1s, timeout: 5s}\n        cache: 1h\n";
    let found = messages(&running(SERVING, keys));
    let want = ["expect", "poll", "save", "cache", "repeat", "retry"]
        .map(|key| format!("V2213 `{key}` does not apply to a background `command:` action"));
    assert_eq!(found, want, "{found:?}");
    let each = messages(&running(SERVING, "        forEach: [1, 2]\n"));
    assert_eq!(each, ["V2213 `forEach` does not apply to a background `command:` action"]);
}

#[test]
fn a_refused_key_on_a_background_command_says_where_it_belongs() {
    let compiled = feed(APIS, &running(SERVING, "        retry: 2\n"));
    let found = compiled.diagnostics.iter().find(|found| found.code == Code::V2213).unwrap();
    assert_eq!(found.primary.text, "a background command keeps running; it has no result to check, save or repeat");
    assert_eq!(found.help[0], "check what it serves in a later step; remove it here");
    assert_eq!(found.fixes.len(), 0);
}

#[test]
fn a_background_command_takes_id_timeout_and_vars() {
    let keys = "        id: server\n        timeout: 5s\n        vars: {a: 1}\n";
    assert_eq!(messages(&running(SERVING, keys)), Vec::<String>::new());
}
