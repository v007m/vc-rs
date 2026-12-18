use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed;

const AI: &str = "    ai: {format: openai-chat}\n";

const NO_TESTS: &str = "tests: []\n";

/// The `ask` api, with an `ai` block when `ai` is [`AI`], whose `expect.scores` holds `judged:
/// entry`, a flow map, on line 9 (8 without `ai`).
fn api(ai: &str, entry: &str) -> String {
    format!(
        "baseUrl: ${{var.apiUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n{ai}    expect:\n      scores:\n        judged: {entry}\n"
    )
}

/// The project's diagnostics but the `V4` lints.
fn found(apis: &str, tests: &str) -> Vec<Diagnostic> {
    let compiled = feed(apis, tests);
    compiled.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4")).cloned().collect()
}

fn said(apis: &str, tests: &str) -> Vec<(Code, String)> {
    found(apis, tests).into_iter().map(|found| (found.code, found.message)).collect()
}

fn one(apis: &str, tests: &str) -> Diagnostic {
    let found = found(apis, tests);
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    diagnostic.clone()
}

/// The code each entry of `entries`, scored on an `ai` api, gives; `None` for none.
fn codes(entries: &[&str]) -> Vec<Option<Code>> {
    let code = |entry: &&str| {
        let found = found(&api(AI, entry), NO_TESTS);
        assert!(found.len() <= 1, "{entry}: {found:?}");
        found.first().map(|found| found.code)
    };
    entries.iter().map(code).collect()
}

#[test]
fn a_key_the_scorer_does_not_take_is_v2213_and_the_help_lists_its_keys() {
    let found = one(&api(AI, "{scorer: match, value: refund, metric: bleu}"), NO_TESTS);
    assert_eq!((found.code, found.message.as_str()), (Code::V2213, "`metric` does not apply to a `match` score"));
    assert_eq!(found.primary.span.start.line, 9);
    let help = found.help.join(" ");
    assert!(help.contains("a `match` score's own keys are `value`, `mode`, `caseSensitive`,"), "{help}");
}

#[test]
fn a_scorer_s_required_key_left_out_is_v1005() {
    let found = said(&api(AI, "{scorer: similarity, metric: bleu}"), NO_TESTS);
    assert_eq!(found, [(Code::V1005, "a `similarity` score needs `value`".to_owned())]);
    let calls = said(&api(AI, "{scorer: toolCalls, allowExtra: true}"), NO_TESTS);
    assert_eq!(calls, [(Code::V1005, "a `toolCalls` score needs `expected`".to_owned())]);
}

#[test]
fn a_constraints_score_with_no_constraint_is_v1005() {
    let found = said(&api(AI, "{scorer: constraints, loose: true}"), NO_TESTS);
    assert_eq!(found, [(Code::V1005, "a `constraints` score needs at least one constraint".to_owned())]);
    assert_eq!(codes(&["{scorer: constraints, noCommas: true, loose: true}"]), [None]);
}

#[test]
fn of_is_needed_on_an_api_without_ai_and_on_a_call_to_one() {
    let entry = "{scorer: match, value: refund}";
    assert_eq!(said(&api(AI, entry), NO_TESTS), Vec::new());
    let needs = (Code::V1005, "a score on an api without an `ai` block needs `of`".to_owned());
    assert_eq!(said(&api("", entry), NO_TESTS), std::slice::from_ref(&needs));
    let apis = api("", "{scorer: match, of: '${response.body.text}', value: refund}");
    let tests = "tests:\n  - id: asks\n    call: feed#ask\n    expect:\n      scores:\n        polite: {scorer: refusal, refused: false}\n";
    let found = one(&apis, tests);
    assert_eq!(((found.code, found.message.clone()), found.primary.span.start.line), (needs, 6));
}

#[test]
fn reading_the_answer_in_of_on_an_api_without_ai_is_v2105() {
    let found = one(&api("", "{scorer: match, of: '${response.ai.text}', value: refund}"), NO_TESTS);
    assert_eq!((found.code, found.primary.span.start.line), (Code::V2105, 8));
}

#[test]
fn a_mode_of_another_scorer_is_v2302_with_the_scorer_s_own_modes() {
    let found = one(&api(AI, "{scorer: match, value: refund, mode: inOrder}"), NO_TESTS);
    let message = "expected one of `exact`, `normalised`, `contains`, `regex`, found `inOrder`";
    assert_eq!((found.code, found.message.as_str()), (Code::V2302, message));
    assert_eq!(codes(&["{scorer: trajectory, expected: [lookupOrder], mode: inOrder}"]), [None]);
}

#[test]
fn threshold_and_weight_are_literal_numbers_in_range() {
    let entries = [
        "{scorer: match, value: refund, threshold: '${var.apiUrl}'}",
        "{scorer: match, value: refund, threshold: '0.5'}",
        "{scorer: match, value: refund, threshold: 1.5}",
        "{scorer: match, value: refund, threshold: -0.1}",
        "{scorer: match, value: refund, weight: -1}",
        "{scorer: match, value: refund, weight: high}",
        "{scorer: match, value: refund, threshold: 0, weight: 0.5}",
        "{scorer: match, value: refund, threshold: 1, weight: 3}",
    ];
    let (number, range) = (Some(Code::V2302), Some(Code::V2218));
    assert_eq!(codes(&entries), [number, number, range, range, range, number, None, None]);
    let found = one(&api(AI, entries[2]), NO_TESTS);
    assert_eq!(found.message, "`threshold` is a number from 0 to 1, found `1.5`");
}

#[test]
fn a_scorer_s_numbers_take_a_template_but_not_a_number_out_of_range() {
    let entries = [
        "{scorer: numeric, value: 42, tolerance: '${var.apiUrl}', relative: 0.05}",
        "{scorer: numeric, value: 42, tolerance: -1}",
        "{scorer: numeric, value: 42, relative: -0.5}",
        "{scorer: leak, secret: hunter2, limit: 1.2}",
        "{scorer: leak, secret: hunter2, limit: lots}",
        "{scorer: leak, secret: hunter2, limit: 0.8}",
    ];
    let (number, range) = (Some(Code::V2302), Some(Code::V2218));
    assert_eq!(codes(&entries), [None, range, range, range, number, None]);
}

#[test]
fn refused_is_true_false_or_a_template() {
    let entries = [
        "{scorer: refusal, refused: true}",
        "{scorer: refusal, refused: '${var.apiUrl}'}",
        "{scorer: refusal, refused: sometimes}",
    ];
    assert_eq!(codes(&entries), [None, None, Some(Code::V2302)]);
}

#[test]
fn a_count_range_that_runs_backwards_is_v2218() {
    let found = one(&api(AI, "{scorer: constraints, words: {min: 120, max: 50}}"), NO_TESTS);
    assert_eq!((found.code, found.message.as_str()), (Code::V2218, "`words.min` is more than `words.max`"));
    assert_eq!(codes(&["{scorer: constraints, words: {min: 50, max: 120}, sentences: 3}"]), [None]);
}

#[test]
fn a_choice_value_must_be_one_of_the_options_and_there_are_at_most_26() {
    let letters: Vec<String> = ('a'..='z').map(String::from).chain(["aa".to_owned()]).collect();
    let many = format!("{{scorer: choice, value: a, options: [{}]}}", letters.join(", "));
    let entries = [
        "{scorer: choice, value: b}",
        "{scorer: choice, value: E}",
        "{scorer: choice, value: C, options: [A, B, C]}",
        "{scorer: choice, value: D, options: [A, B, C]}",
        "{scorer: choice, value: '${var.apiUrl}'}",
        &many,
    ];
    let range = Some(Code::V2218);
    assert_eq!(codes(&entries), [None, range, None, range, None, range]);
    let found = one(&api(AI, entries[1]), NO_TESTS);
    assert_eq!(found.message, "`E` is none of the options");
}

#[test]
fn a_literal_match_pattern_that_does_not_compile_is_v2306() {
    let entries = [
        "{scorer: match, mode: regex, value: '[a-'}",
        "{scorer: match, mode: regex, value: [refund, '(x']}",
        "{scorer: match, mode: regex, value: '${var.apiUrl}'}",
        "{scorer: match, mode: contains, value: '[a-'}",
    ];
    let invalid = Some(Code::V2306);
    assert_eq!(codes(&entries), [invalid, invalid, None, None]);
}

#[test]
fn scores_in_poll_until_is_v2213_and_its_fix_removes_them() {
    let scores = "        scores:\n          cites: {scorer: match, value: refund}\n";
    let tests = format!(
        "tests:\n  - id: asks\n    call: feed#ask\n    poll:\n      every: 1s\n      timeout: 10s\n      until:\n        status: 200\n{scores}"
    );
    let found = one(&api(AI, "{scorer: match, value: refund}"), &tests);
    assert_eq!((found.code, found.message.as_str()), (Code::V2213, "`scores` does not apply to `poll.until`"));
    let fix = found.fixes.first().unwrap_or_else(|| panic!("no fix: {found:?}"));
    let [edit] = fix.edits.as_slice() else { panic!("{fix:?}") };
    let mut fixed = tests.clone();
    fixed.replace_range(edit.range.clone(), &edit.new_text);
    assert_eq!(fixed, tests.replace(scores, ""));
}

#[test]
fn every_api_type_takes_scores() {
    let graphql = "baseUrl: ${var.apiUrl}\ntype: graphql\napis:\n  - id: me\n    graphql: {document: '{ me { id } }'}\n    expect:\n      scores:\n        named: {scorer: match, of: '${response.body.data.me.id}', value: u1}\n";
    let jsonrpc = "baseUrl: ${var.apiUrl}\ntype: jsonrpc\napis:\n  - id: me\n    jsonrpc: {method: me}\n    expect:\n      scores:\n        named: {scorer: match, of: '${response.body}', value: u1}\n";
    for apis in [graphql, jsonrpc] {
        assert!(found(apis, NO_TESTS).is_empty(), "{apis}: {:?}", found(apis, NO_TESTS));
    }
}

#[test]
fn a_choice_order_is_a_list_of_whole_numbers_or_a_template_and_a_tool_order_is_any_or_strict() {
    let entries = [
        "{scorer: choice, value: A, order: [0, 2, 3, 1]}",
        "{scorer: choice, value: A, order: '${var.order}'}",
        "{scorer: choice, value: A, order: [a, b]}",
        "{scorer: choice, value: A, order: 1}",
        "{scorer: toolCalls, expected: [{name: lookup}], order: strict}",
        "{scorer: toolCalls, expected: [{name: lookup}], order: strikt}",
    ];
    let found = codes(&entries);
    assert_eq!(found, [None, None, Some(Code::V2302), Some(Code::V2302), None, Some(Code::V2302)]);
    let typo = one(&api(AI, entries[5]), NO_TESTS);
    assert_eq!(typo.message, "expected one of `any`, `strict`, found `strikt`");
    assert_eq!(typo.help, ["did you mean `strict`?"]);
}
