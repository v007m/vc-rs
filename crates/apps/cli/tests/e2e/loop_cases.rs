//! The rest of a tool loop's keys end to end (E8 design §15): a test `retry` runs the whole
//! conversation again; `tools` merge from the api file, then the api, then the call; a `call:`
//! tool's cleanup runs when the test ends; a tool api answering 409 gives the model an error
//! result and V5155 (not the profile's refusal); a `matrix` crosses looped tests, each later turn
//! keeping its cell's model; the `tool` root and `$cel` render a result, and a missing argument is
//! the model's mistake (V5154); and `history.bodies: none` keeps a conversation's shape without
//! its texts in the history.

use vc_mock_server::{MockHandle, MockServer};

use crate::loop_tools::{CONFIG, SUPPORT, ended, warned};
use crate::redaction::history_text;
use crate::{ORDERS, Project, SCRIPTED, events, of_kind, said};

/// The chat route, as the mock counts it.
const CHAT: &str = "POST /v1/chat/completions";

/// Runs `tests` (the file `support.talk`) against `server` with `config`, `extra` files,
/// `--reporter json` and `args`; the project is kept for its history.
fn run_on(server: &MockHandle, (config, tests): (&str, &str), extra: &[(&str, &str)], args: &[&str]) -> Ran {
    let mut files = vec![("vibranium.config.yaml", config), SUPPORT, ("services/support/talk.test.yaml", tests)];
    files.extend_from_slice(extra);
    let project = Project::new(&files);
    let mut all = vec!["--reporter", "json"];
    all.extend_from_slice(args);
    let output = project.run(&server.base_url(), &all).output().unwrap();
    Ran { output, project }
}

/// A run's output and its project.
struct Ran {
    output: std::process::Output,
    project: Project,
}

/// The message of the first warning with `code`.
fn warning(output: &std::process::Output, code: &str) -> String {
    let all = events(&output.stdout);
    let found = of_kind(&all, "warned").into_iter().find(|event| event["warning"]["code"] == code);
    found.map(|event| event["warning"]["message"].to_string()).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_retry_runs_the_whole_conversation_again() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: asksAgain
    call: support#agent
    retry: {max: 1, delay: 10ms}
    loop: {max: 3}
    tools: {lookupOrder: {call: scripted#flaky}}
    expect:
      ai: {loop.stopped: answered, 'toolCalls[0].result.attempt': 2}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[SCRIPTED], &[]);
    assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
    let ended = ended(&ran.output);
    assert_eq!(
        ended.iter().map(|(label, status, _)| (label.as_str(), status.as_str())).collect::<Vec<_>>(),
        [("asksAgain", "flaky")]
    );
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count(CHAT), 4, "two model turns an attempt: {stats:?}");
    assert_eq!(stats.count("GET /flaky"), 2, "the tool ran once an attempt: {stats:?}");
}

/// `merged#agent` calls its three declared tools in turn (`?tools=chain`); the file answers all
/// three, the api two of them.
const MERGED: (&str, &str) = (
    "services/merged/merged.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
tools: {lookupOrder: fromFile, cancelOrder: fromFile, refund: fromFile}
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    query: {tools: chain}
    tools: {cancelOrder: fromApi, refund: fromApi}
    body:
      model: gpt-4o
      messages: [{role: user, content: hi}]
      tools:
        - {type: function, function: {name: lookupOrder}}
        - {type: function, function: {name: cancelOrder}}
        - {type: function, function: {name: refund}}
",
);

#[tokio::test(flavor = "multi_thread")]
async fn tools_merge_from_the_file_then_the_api_then_the_call() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: ownsOne
    call: merged#agent
    loop: {max: 4}
    tools: {refund: fromCall}
    expect:
      ai:
        loop.stopped: answered
        'toolCalls[*].name': [lookupOrder, cancelOrder, refund]
        'toolCalls[*].result': [fromFile, fromApi, fromCall]
  - id: ownsNone
    call: merged#agent
    loop: {max: 4}
    expect:
      ai: {'toolCalls[*].result': [fromFile, fromApi, fromApi]}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[MERGED], &[]);
    assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
    assert_eq!(ended(&ran.output).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_tools_cleanup_runs_when_the_test_ends() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: createsAnOrder
    steps:
      - id: chat
        call: support#agent
        loop: {max: 3}
        tools:
          lookupOrder: {call: orders#create, result: {id: '${response.body.id}'}}
        expect:
          ai: {'toolCalls[0].result.id': {$exists: true}}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[ORDERS], &["--profile", "ops"]);
    assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count("POST /orders"), 1, "{stats:?}");
    assert_eq!(stats.count("DELETE /orders/{id}"), 1, "the tool's order was deleted: {stats:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_api_answering_409_gives_the_model_an_error_and_warns_v5155() {
    let server = MockServer::start().await.unwrap();
    let conflicts = (
        "services/conflicts/conflicts.api.yaml",
        "baseUrl: ${var.baseUrl}\napis:\n  - id: get\n    path: /status/409\n",
    );
    let tests = "\
tests:
  - id: hearsTheConflict
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {call: conflicts#get}}
    expect:
      ai: {loop.stopped: answered, 'toolCalls[0].error': {$contains: '409'}, text: {$contains: error}}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[conflicts], &[]);
    assert_eq!(ran.output.status.code(), Some(0), "the step goes on: {}", said(&ran.output));
    let message = warning(&ran.output, "V5155");
    assert!(message.contains("lookupOrder") && message.contains("conflicts#get"), "{}", said(&ran.output));
    assert!(!message.contains("agents.call"), "a status, not the profile: {message}");
    assert_eq!(server.stats().await.unwrap().count("GET /status/{code}"), 1, "the call was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_matrix_crosses_looped_tests_and_each_turn_keeps_its_cells_model() {
    let server = MockServer::start().await.unwrap();
    let models = (
        "services/models/models.api.yaml",
        "baseUrl: ${var.baseUrl}\nai: {format: openai-chat}\napis:\n  - id: agent\n    method: POST\n    path: /v1/chat/completions\n    body: {model: '${var.model}', messages: [{role: user, content: hi}], tools: [{type: function, function: {name: lookupOrder}}]}\n",
    );
    let tests = "\
tests:
  - id: asksEachModel
    call: models#agent
    matrix: {model: [gpt-4o, gpt-4.1]}
    loop: {max: 3}
    tools: {lookupOrder: shipped}
    expect:
      ai: {loop.stopped: answered, turns: {$length: 2}}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[models], &[]);
    assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
    let all = events(&ran.output.stdout);
    let mut labels: Vec<String> = of_kind(&all, "testFinished")
        .iter()
        .map(|event| event["label"].as_str().unwrap_or_default().to_owned())
        .collect();
    labels.sort();
    assert_eq!(labels, ["support.talk#asksEachModel [model=gpt-4.1]", "support.talk#asksEachModel [model=gpt-4o]"]);
    let sent = server.requests().await.unwrap();
    let asked = |model: &str| sent.iter().filter(|recorded| recorded.body["model"] == model).count();
    assert_eq!((asked("gpt-4o"), asked("gpt-4.1")), (2, 2), "both turns of a cell keep its model");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tool_root_and_cel_render_a_result_and_a_missing_argument_warns_v5154() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: readsTheToolRoot
    call: support#agent
    vars: {mode: forever}
    loop: {max: 3}
    tools:
      lookupOrder:
        result:
          name: '${tool.name}'
          id: '${tool.id}'
          turn: '${tool.turn}'
          index: '${tool.index}'
          calls: '${tool.calls}'
          known: {$cel: \"tool.args.q == 'where is 4411' ? 'shipped' : 'unknown'\"}
    expect:
      ai:
        loop.stopped: {$in: [max]}
        'toolCalls[1].result.name': lookupOrder
        'toolCalls[1].result.turn': 2
        'toolCalls[1].result.index': 1
        'toolCalls[1].result.calls': 2
        'toolCalls[1].result.known': shipped
      cel: {pairs: \"response.ai.toolCalls[1].result.id == response.ai.toolCalls[1].id\"}
  - id: missesAnArgument
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {result: '${tool.args.orderId}'}}
    expect:
      ai: {loop.stopped: answered, 'toolCalls[0].error': {$contains: orderId}}
";
    let ran = run_on(&server, (CONFIG.1, tests), &[], &[]);
    assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
    assert!(warned(&ran.output).contains(&"V5154".to_owned()), "{}", said(&ran.output));
}

#[tokio::test(flavor = "multi_thread")]
async fn history_bodies_none_keeps_a_conversations_shape_without_its_texts() {
    let tests = "\
tests:
  - id: looksUp
    call: support#agent
    vars: {ask: where is Qx81-order}
    loop: {max: 3}
    tools: {lookupOrder: Wv52-shipped}
";
    let words = ["Qx81-order", "Wv52-shipped"];
    for (bodies, kept) in [("all", true), ("none", false)] {
        let server = MockServer::start().await.unwrap();
        let config = CONFIG.1.replace("bodies: all", &format!("bodies: {bodies}"));
        let ran = run_on(&server, (&config, tests), &[], &[]);
        assert_eq!(ran.output.status.code(), Some(0), "{}", said(&ran.output));
        let history = history_text(&ran.project.path().join(".vibranium/history.db"));
        for text in words {
            assert_eq!(history.contains(text), kept, "{bodies}: {text} in the history");
        }
        assert!(history.contains("lookupOrder") && history.contains("answered"), "{bodies}: names and stop stay");
    }
}
