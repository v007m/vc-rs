use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed;

/// The `chat` api: `type`, then an `ai` block when `ai` is not empty, then `rest`.
fn api(kind: &str, ai: &str, rest: &str) -> String {
    let ai = if ai.is_empty() { String::new() } else { format!("    ai: {ai}\n") };
    format!(
        "baseUrl: ${{var.apiUrl}}\napis:\n  - id: chat\n    type: {kind}\n    method: POST\n    path: /chat\n{ai}{rest}"
    )
}

/// The diagnostics of the api file `apis` and the test file `tests`, but the `V4` lints.
fn problems(apis: &str, tests: &str) -> Vec<Diagnostic> {
    let compiled = feed(apis, tests);
    compiled.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4")).cloned().collect()
}

/// `(code, line, column)` of each diagnostic.
fn spots(found: &[Diagnostic]) -> Vec<(Code, u32, u32)> {
    found.iter().map(|found| (found.code, found.primary.span.start.line, found.primary.span.start.column)).collect()
}

const CHAT: &str = "{format: openai-chat}";

#[test]
fn expect_ai_and_rate_on_an_api_without_ai_are_v2213() {
    let checks = "    expect:\n      ai: {text: hi}\n      rate: {outputTokens: {$gte: 1}}\n";
    let found = problems(&api("http", "", checks), "tests: []\n");
    assert_eq!(spots(&found), [(Code::V2213, 8, 7), (Code::V2213, 9, 7)], "{found:?}");
    assert_eq!(found[0].message, "`ai` does not apply to an api without an `ai` block");
    assert!(found[1].help.iter().any(|help| help.contains("ai: {format: openai-chat}")), "{:?}", found[1].help);
    assert_eq!(problems(&api("http", CHAT, checks), "tests: []\n"), [], "an `ai` api has both");
    assert_eq!(problems(&api("sse", "false", checks), "tests: []\n").len(), 2, "`ai: false` reads no answer");
}

#[test]
fn a_call_s_expect_and_poll_until_check_the_api_it_reaches() {
    let tests = "\
tests:
  - id: asksTheModel
    call: feed#chat
    expect:
      ai: {text: hi}
    poll:
      until:
        rate: {outputTokens: {$gte: 1}}
      every: 1s
      timeout: 5s
";
    let found = problems(&api("http", "", ""), tests);
    assert_eq!(spots(&found), [(Code::V2213, 5, 7), (Code::V2213, 8, 9)], "{found:?}");
    let file_block =
        "baseUrl: ${var.apiUrl}\nai: {format: anthropic}\napis:\n  - id: chat\n    method: POST\n    path: /chat\n";
    assert_eq!(problems(file_block, tests), [], "the file's block counts");
}

#[test]
fn token_timings_need_an_sse_api_with_ai() {
    let checks = "    expect:\n      timing: {total: {$lt: 5s}, firstToken: {$lt: 800ms}, perToken: {$lt: 50ms}}\n";
    let whole = problems(&api("http", CHAT, checks), "tests: []\n");
    assert_eq!(spots(&whole), [(Code::V2213, 9, 34), (Code::V2213, 9, 60)], "{whole:?}");
    assert_eq!(whole[0].message, "`firstToken` does not apply to an `http` api");
    assert!(whole[0].help.iter().any(|help| help.contains("`type: sse`")), "{:?}", whole[0].help);
    let unread = problems(&api("sse", "", checks), "tests: []\n");
    assert_eq!(unread.len(), 2, "{unread:?}");
    assert_eq!(unread[0].message, "`firstToken` does not apply to an api without an `ai` block");
    assert_eq!(problems(&api("sse", CHAT, checks), "tests: []\n"), []);
}

#[test]
fn a_read_of_the_answer_in_save_or_poll_until_is_v2105() {
    let saves = "    save:\n      answer: ${response.ai.text}\n      speed: ${response.rate.outputTokens}\n";
    let found = problems(&api("http", "", saves), "tests: []\n");
    assert_eq!(spots(&found), [(Code::V2105, 8, 15), (Code::V2105, 9, 14)], "{found:?}");
    assert_eq!(found[0].message, "`response.ai` has no value here: the api has no `ai` block");
    let tests = "\
tests:
  - id: waitsForTheFirstToken
    call: feed#chat
    poll:
      until:
        body: {match: {done: '${response.timing.firstToken}'}}
        cel: {untimed: '!has(response.timing.firstToken)'}
      every: 1s
      timeout: 5s
    save:
      first: ${response.timing.firstAnswerToken}
";
    let timed = problems(&api("http", CHAT, ""), tests);
    assert_eq!(spots(&timed), [(Code::V2105, 6, 31), (Code::V2105, 11, 14)], "a CEL check may ask: {timed:?}");
    assert!(timed[1].message.starts_with("`response.timing.firstAnswerToken` has no value here"), "{timed:?}");
    let streamed = "tests:\n  - id: streamsFast\n    call: feed#chat\n    expect:\n      body: {match: {first: '${response.timing.firstToken}'}}\n    save:\n      first: ${response.timing.firstAnswerToken}\n";
    assert_eq!(problems(&api("sse", CHAT, saves), streamed), [], "an `sse` api with `ai` has them all");
}
