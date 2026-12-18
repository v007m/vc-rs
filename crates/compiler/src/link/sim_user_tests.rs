//! A loop's simulated user (D1371, D1365): what it is built into, and each diagnostic of its api,
//! its turns and its stop word, with real YAML.

use vc_diagnostics::Code;
use vc_model::{AgentLoop, Program};

use crate::testing::{file, spots};
use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

/// An agent api, then `user`, the api that plays the user.
fn apis(user: &str) -> String {
    format!(
        "baseUrl: ${{var.apiUrl}}\nai: {{format: openai-chat}}\napis:\n  - id: agent\n    method: POST\n    path: /v1/chat/completions\n    body: {{model: m, messages: [{{role: user, content: hi}}]}}\n{user}"
    )
}

/// A customer api that plays the user.
const CUSTOMER: &str =
    "  - id: customer\n    method: POST\n    path: /v1/chat\n    body: {model: u, messages: '${prompt.messages}'}\n";

/// One that answers vectors.
const VECTORS: &str = "  - id: customer\n    method: POST\n    path: /v1/embeddings\n    ai: {format: openai-embeddings}\n    body: {input: '${prompt.texts}'}\n";

/// One that saves and reads no prompt.
const NOISY: &str = "  - id: customer\n    method: POST\n    path: /v1/chat\n    body: {model: u, messages: []}\n    save: {said: '${response.body}'}\n";

fn compile(user: &str, tests: &str) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/feed/feed.api.yaml", &apis(user)),
        file("services/feed/live.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

/// One test whose one step talks with the agent under `looped`, indented under `loop:`.
fn step(looped: &str) -> String {
    let looped = looped.replace('\n', "\n          ");
    format!("tests:\n  - id: talks\n    steps:\n      - call: feed#agent\n        loop:\n          {looped}\n")
}

fn codes(compiled: &Compiled) -> Vec<Code> {
    spots(compiled).into_iter().map(|(code, ..)| code).collect()
}

fn looped(program: &Program) -> &AgentLoop {
    program.actions.iter().find_map(|action| action.agent_loop.as_deref()).unwrap()
}

#[test]
fn a_simulated_user_is_built_with_its_api_scenario_turns_and_stop_word() {
    let tests =
        step("max: 20\nuser:\n  api: feed#customer\n  scenario: 'You want a refund.'\n  turns: 6\n  stop: DONE");
    let compiled = compile(CUSTOMER, &tests);
    assert_eq!(codes(&compiled), [], "{:?}", compiled.diagnostics);
    let program = compiled.program.unwrap();
    let user = looped(&program).user.as_ref().unwrap();
    assert_eq!(program.str(user.api.sym()), Some("feed#customer"));
    assert_eq!((user.turns, user.stop.as_str()), (6, "DONE"));
    assert_eq!(user.scenario.as_literal(), Some("You want a refund."));
}

#[test]
fn turns_and_stop_have_defaults() {
    let compiled = compile(CUSTOMER, &step("user: {api: feed#customer, scenario: hi}"));
    assert_eq!(codes(&compiled), []);
    let program = compiled.program.unwrap();
    let user = looped(&program).user.as_ref().unwrap();
    assert_eq!((user.turns, user.stop.as_str()), (5, "###STOP###"));
}

#[test]
fn the_user_api_is_named_literally_and_must_exist() {
    let templated = compile(CUSTOMER, &step("user: {api: '${var.apiUrl}', scenario: hi}"));
    assert!(codes(&templated).contains(&Code::V2302), "{:?}", templated.diagnostics);
    let unknown = compile(CUSTOMER, &step("user: {api: feed#nobody, scenario: hi}"));
    assert!(codes(&unknown).contains(&Code::V2003));
    let bare = compile(CUSTOMER, &step("user: {scenario: hi}"));
    assert!(codes(&bare).contains(&Code::V1005), "`api` is required");
}

#[test]
fn the_user_api_is_held_to_a_model_apis_rules() {
    let noisy = compile(NOISY, &step("user: {api: feed#customer, scenario: hi}"));
    assert_eq!(codes(&noisy), [Code::V2219, Code::V2219], "it saves and reads no prompt");
    let message = &noisy.diagnostics.iter().next().unwrap().message;
    assert_eq!(message, "the api a simulated user names has `save`");
    let vectors = compile(VECTORS, &step("user: {api: feed#customer, scenario: hi}"));
    assert_eq!(codes(&vectors), [Code::V2219], "it answers no text");
}

#[test]
fn a_step_may_not_call_the_user_api_and_the_loop_may_not_talk_with_it() {
    let called = format!("{}      - call: feed#customer\n", step("user: {api: feed#customer, scenario: hi}"));
    let compiled = compile(CUSTOMER, &called);
    assert_eq!(codes(&compiled), [Code::V2221]);
    assert_eq!(
        compiled.diagnostics.iter().next().unwrap().message,
        "`feed#customer` is the api of a simulated user, which only it calls"
    );
    let itself = step("user: {api: feed#customer, scenario: hi}").replace("call: feed#agent", "call: feed#customer");
    assert!(codes(&compile(CUSTOMER, &itself)).contains(&Code::V2224), "a loop cannot talk with its user api");
}

#[test]
fn a_prompt_read_in_the_user_api_is_bound() {
    let free = compile(CUSTOMER, "tests:\n  - id: pings\n    call: feed#agent\n");
    assert!(codes(&free).contains(&Code::V2221), "no loop names `customer`, so its `prompt` is unbound");
    let named = compile(CUSTOMER, &step("user: {api: feed#customer, scenario: hi}"));
    assert_eq!(codes(&named), []);
}

#[test]
fn a_max_too_low_for_every_user_turn_is_v4027() {
    let low = compile(CUSTOMER, &step("max: 6\nuser: {api: feed#customer, scenario: hi, turns: 6}"));
    assert_eq!(codes(&low), [Code::V4027]);
    let found = low.diagnostics.iter().next().unwrap();
    assert_eq!(found.message, "`loop.max: 6` is too few model calls for the opening and 6 simulated-user turns");
    let default = compile(CUSTOMER, &step("max: 5\nuser: {api: feed#customer, scenario: hi}"));
    assert_eq!(codes(&default), [Code::V4027], "5 turns by default");
    assert_eq!(codes(&compile(CUSTOMER, &step("max: 7\nuser: {api: feed#customer, scenario: hi, turns: 6}"))), []);
}

#[test]
fn turns_and_stop_are_checked() {
    let many = compile(CUSTOMER, &step("max: 60\nuser: {api: feed#customer, scenario: hi, turns: 51}"));
    assert_eq!(codes(&many), [Code::V2302], "at most 50");
    assert!(
        codes(&compile(CUSTOMER, &step("user: {api: feed#customer, scenario: hi, turns: 0}"))).contains(&Code::V2302)
    );
    let empty = compile(CUSTOMER, &step("user: {api: feed#customer, scenario: hi, stop: ' '}"));
    assert_eq!(codes(&empty), [Code::V2302]);
}

#[test]
fn a_load_mix_test_that_reaches_a_simulated_user_is_v2213() {
    let tests = step("user: {api: feed#customer, scenario: hi}");
    let load = "mix:\n  - {test: feed.live#talks, weight: 1}\nstages:\n  - {duration: 1m, users: 2}\n";
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/feed/feed.api.yaml", &apis(CUSTOMER)),
        file("services/feed/live.test.yaml", &tests),
        file("load/peak.load.yaml", load),
    ];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    let found: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2213).collect();
    assert_eq!(found.len(), 1, "{:?}", compiled.diagnostics);
    assert!(found[0].message.contains("a load run has no simulated users"), "{}", found[0].message);
}
