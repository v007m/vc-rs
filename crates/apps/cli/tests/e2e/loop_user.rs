//! A simulated user end to end against the mock's fake user (E8b, D1371, D1372, D1391): it
//! answers each plain reply until it writes its stop word (`stopped: user`) or its turns run out
//! (`turns`), `max` still fails the step, its scenario renders in the step's scope, the budget
//! that refuses its turns fails the step with V5156 and the turns it did not use go back, and a
//! load mix that reaches it is V2213.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::loop_tools::{CONFIG, ended, run};
use crate::{Project, said};

/// `helpdesk#chat`, an agent with no tools that echoes the last user line, and `users#customer`,
/// the simulated user, both on the mock's Chat Completions route.
const APIS: [(&str, &str); 2] = [
    (
        "services/helpdesk/helpdesk.api.yaml",
        "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: chat
    method: POST
    path: /v1/chat/completions
    vars: {ask: 'Hi, my kettle arrived broken.'}
    body:
      model: gpt-4o
      messages: [{role: user, content: '${var.ask}'}]
",
    ),
    (
        "services/users/users.api.yaml",
        "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: customer
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4.1-mini, messages: '${prompt.messages}'}
",
    ),
];

/// A test `id` talking with a user who says `lines` (`|` apart), within `max` and `turns`.
fn talk(id: &str, lines: &str, (max, turns): (u32, u32)) -> String {
    format!(
        "  - id: {id}\n    call: helpdesk#chat\n    loop:\n      max: {max}\n      user: {{api: users#customer, scenario: 'You are Sam. [[mock-user: {lines}]]', turns: {turns}}}\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_talks_until_its_stop_word_or_its_last_turn_and_max_still_fails() {
    let tests = format!(
        "tests:\n{}    expect:\n      ai:\n        loop.stopped: user\n        text: 'echo: I want a refund'\n        'turns[0].user.text': I want a refund\n        'turns[1].user.text': '###STOP###'\n        loop.user.turns: 2\n{}    expect:\n      ai: {{loop.stopped: turns, text: 'echo: two', loop.user.turns: 2}}\n{}",
        talk("stopsWhenDone", "I want a refund", (6, 5)),
        talk("runsOutOfTurns", "one | two | three", (6, 2)),
        talk("hitsMax", "a | b | c | d", (2, 5)),
    );
    let output = run(&tests, &APIS, &[]).await;
    let ended = ended(&output);
    let outcomes: Vec<(&str, &str, &Value)> =
        ended.iter().map(|(label, status, code)| (label.as_str(), status.as_str(), code)).collect();
    assert_eq!(outcomes.len(), 3, "{}", said(&output));
    assert!(outcomes.contains(&("stopsWhenDone", "passed", &Value::Null)), "{outcomes:?} {}", said(&output));
    assert!(outcomes.contains(&("runsOutOfTurns", "passed", &Value::Null)), "{outcomes:?}");
    assert!(outcomes.contains(&("hitsMax", "failed", &Value::from("V5153"))), "{outcomes:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_scenario_renders_in_the_steps_scope() {
    let tests = "\
tests:
  - id: repeatsItself
    call: helpdesk#chat
    vars: {ask: Where is my kettle}
    loop:
      max: 4
      user: {api: users#customer, scenario: '[[mock-user: ${var.ask} again]]', turns: 1}
    expect:
      ai: {text: 'echo: Where is my kettle again'}
";
    let output = run(tests, &APIS, &[]).await;
    assert_eq!(ended(&output), [("repeatsItself".to_owned(), "passed".to_owned(), Value::Null)], "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_booking_fails_the_step_and_unused_turns_go_back() {
    let refused = format!("tests:\n{}", talk("wantsTooMuch", "hello", (12, 5)));
    let output = run(&refused, &APIS, &["--set", "ai.budget.users.calls=4"]).await;
    assert_eq!(ended(&output), [("wantsTooMuch".to_owned(), "failed".to_owned(), Value::from("V5156"))]);
    assert!(said(&output).contains("simulated-user budget is spent: 0 of 4 calls"), "{}", said(&output));
    let both = format!("tests:\n{}{}", talk("first", "hello", (12, 5)), talk("second", "hello", (12, 5)));
    let set = ["--set", "ai.budget.users.calls=7", "--set", "limits.concurrency=1"];
    let output = run(&both, &APIS, &set).await;
    let statuses: Vec<String> = ended(&output).into_iter().map(|(_, status, _)| status).collect();
    assert_eq!(statuses, ["passed", "passed"], "two asks used, three given back: {}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_mix_that_reaches_a_simulated_user_is_v2213() {
    let server = MockServer::start().await.unwrap();
    let tests = format!("tests:\n{}", talk("talks", "hello", (4, 1)));
    let scenario = "mix:\n  - test: helpdesk.talk#talks\n    weight: 1\nstages:\n  - {duration: 1s, users: 1}\n";
    let files = [
        CONFIG,
        APIS[0],
        APIS[1],
        ("services/helpdesk/talk.test.yaml", tests.as_str()),
        ("load/helpdesk/peak.load.yaml", scenario),
    ];
    let project = Project::new(&files);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "helpdesk.peak", "--set", &base]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("V2213") && said(&output).contains("no simulated users"), "{}", said(&output));
}
