//! A tool loop's keys end to end against the mock's model (E8, D1350–D1360, D1375): each `tools`
//! source, `until`, `max` and its default check (V5153) or a check that measures it, an unknown
//! tool (V5154), a turn with more calls than a turn may hold (V5156), and a `call:` tool that
//! changes data, refused under a profile that does not allow it and sent under one that does,
//! with a final-state call deciding the test.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::{Project, events, of_kind, said};

/// The default profile `dev`, and `ops`, whose agents may change data.
pub const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n  - id: ops\n    agents:\n      call: {read: allow, change: allow}\nvars: {baseUrl: 'http://x'}\nhistory: {bodies: all}\n",
);

/// `support#agent`: the mock's Chat Completions route declaring `lookupOrder` and `cancelOrder`,
/// asking `${var.ask}`, the mock's `?tools=` mode in `${var.mode}`.
pub const SUPPORT: (&str, &str) = (
    "services/support/support.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    vars: {mode: first, ask: where is 4411}
    query: {tools: '${var.mode}'}
    body:
      model: gpt-4o
      messages: [{role: user, content: '${var.ask}'}]
      tools: [{type: function, function: {name: lookupOrder}}, {type: function, function: {name: cancelOrder}}]
",
);

/// `orders#create`, `orders#get` and `orders#cancel` (a `PATCH`, so it changes data).
const ORDERS: (&str, &str) = (
    "services/orders/orders.api.yaml",
    "\
baseUrl: ${var.baseUrl}
apis:
  - id: create
    method: POST
    path: /orders
    body: {item: kettle, status: processing}
  - id: get
    path: /orders/${var.orderId}
  - id: cancel
    method: PATCH
    path: /orders/${var.orderId}
    body: {status: cancelled}
",
);

/// Runs `tests` (the file `support.talk`) with `extra` files, `--reporter json` and `args`.
pub async fn run(tests: &str, extra: &[(&str, &str)], args: &[&str]) -> std::process::Output {
    let server = MockServer::start().await.unwrap();
    let mut files = vec![CONFIG, SUPPORT, ("services/support/talk.test.yaml", tests)];
    files.extend_from_slice(extra);
    let project = Project::new(&files);
    let mut all = vec!["--reporter", "json"];
    all.extend_from_slice(args);
    project.run(&server.base_url(), &all).output().unwrap()
}

/// Each test's `(label, status, failure code)`.
pub fn ended(output: &std::process::Output) -> Vec<(String, String, Value)> {
    let all = events(&output.stdout);
    let finished = of_kind(&all, "testFinished").into_iter();
    let label = |event: &Value| event["test"].as_str().unwrap_or_default().rsplit('#').next().unwrap_or("").to_owned();
    finished
        .map(|event| {
            (label(event), event["status"].as_str().unwrap_or("").to_owned(), event["failure"]["code"].clone())
        })
        .collect()
}

/// The codes of the run's warnings.
pub fn warned(output: &std::process::Output) -> Vec<String> {
    let all = events(&output.stdout);
    of_kind(&all, "warned").iter().filter_map(|event| event["warning"]["code"].as_str().map(str::to_owned)).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn each_tools_source_gives_the_model_its_result() {
    let tests = "\
tests:
  - id: templated
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {result: {asked: '${tool.args.q}', status: shipped}}}
    expect:
      ai: {loop.stopped: answered, text: {$contains: shipped}, 'toolCalls[0].result.asked': where is 4411}
  - id: listed
    call: support#agent
    vars: {mode: forever}
    loop: {max: 3}
    tools: {lookupOrder: {results: [packed, shipped]}}
    expect:
      ai:
        loop.stopped: {$in: [max]}
        'toolCalls[0].result': packed
        'toolCalls[1].result': shipped
        'toolCalls[2].error': {$contains: not run}
  - id: erred
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {error: 'no order for ${tool.args.q}'}}
    expect:
      ai: {'toolCalls[0].error': no order for where is 4411, text: {$contains: no order}}
  - id: filed
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: {$file: tools/order.json}}
    expect:
      ai: {'toolCalls[0].result.status': packed, text: {$contains: packed}}
";
    let order = ("services/support/tools/order.json", "{\"orderId\": \"4411\", \"status\": \"packed\"}");
    let output = run(tests, &[order], &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(ended(&output).len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn until_stops_early_and_max_fails_with_v5153_unless_a_check_measures_it() {
    let tests = "\
tests:
  - id: stopsEarly
    call: support#agent
    vars: {mode: forever}
    loop:
      max: 5
      until: {ai: {'toolCalls[*].name': {$some: {$eq: lookupOrder}}}}
    tools: {lookupOrder: shipped}
    expect:
      ai: {loop.stopped: until}
  - id: measured
    call: support#agent
    vars: {mode: forever}
    loop: {max: 2}
    tools: {lookupOrder: shipped}
    expect:
      ai: {loop.stopped: {$in: [answered, max]}}
  - id: capped
    call: support#agent
    vars: {mode: forever}
    loop: {max: 2}
    tools: {lookupOrder: shipped}
";
    let output = run(tests, &[], &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let ended = ended(&output);
    let status =
        |label: &str| ended.iter().find(|(at, ..)| at == label).map(|(_, status, code)| (status.clone(), code.clone()));
    assert_eq!(status("stopsEarly"), Some(("passed".to_owned(), Value::Null)), "{}", said(&output));
    assert_eq!(status("measured"), Some(("passed".to_owned(), Value::Null)));
    assert_eq!(status("capped"), Some(("failed".to_owned(), "V5153".into())));
    let all = events(&output.stdout);
    let capped = of_kind(&all, "testFinished").into_iter().find(|event| event["failure"]["code"] == "V5153");
    let message = capped.map(|event| event["failure"]["message"].to_string()).unwrap_or_default();
    assert!(message.contains("max: 2") && message.contains("lookupOrder"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_tool_warns_v5154_and_a_turn_of_too_many_calls_fails_v5156() {
    let declared: Vec<String> = (1..=33).map(|n| format!("{{type: function, function: {{name: t{n}}}}}")).collect();
    let wide = format!(
        "baseUrl: ${{var.baseUrl}}\nai: {{format: openai-chat}}\napis:\n  - id: wide\n    method: POST\n    path: /v1/chat/completions\n    query: {{tools: all}}\n    body: {{model: gpt-4o, messages: [{{role: user, content: hi}}], tools: [{}]}}\n",
        declared.join(", ")
    );
    let tests = "\
tests:
  - id: unknownTool
    call: support#agent
    vars: {mode: unknown}
    loop: {max: 3}
    tools: {lookupOrder: shipped}
    expect:
      ai: {loop.stopped: answered, 'toolCalls[0].error': {$contains: undeclaredTool}}
  - id: tooMany
    call: wide#wide
    loop: {max: 3}
    tools: {t1: one}
";
    let output = run(tests, &[("services/wide/wide.api.yaml", &wide)], &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(warned(&output).contains(&"V5154".to_owned()), "{}", said(&output));
    let ended = ended(&output);
    assert!(ended.contains(&("unknownTool".to_owned(), "passed".to_owned(), Value::Null)), "{ended:?}");
    assert!(ended.contains(&("tooMany".to_owned(), "failed".to_owned(), "V5156".into())), "{ended:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_tool_is_refused_under_the_default_profile_and_sent_under_one_that_allows_it() {
    let tests = "\
tests:
  - id: cancelsTheOrder
    steps:
      - call: orders#create
        save: {orderId: '${response.body.id}'}
      - id: chat
        call: support#agent
        vars: {ask: cancel 4411}
        loop: {max: 3}
        tools:
          lookupOrder:
            call: orders#cancel
            vars: {orderId: '${var.orderId}'}
            result: {status: '${response.body.status}'}
      - call: orders#get
        expect:
          body: {match: {status: cancelled}}
";
    let refused = run(tests, &[ORDERS], &[]).await;
    assert_eq!(refused.status.code(), Some(1), "the order was never cancelled: {}", said(&refused));
    let all = events(&refused.stdout);
    let warning = of_kind(&all, "warned").into_iter().find(|event| event["warning"]["code"] == "V5155");
    let message = warning.map(|event| event["warning"]["message"].to_string()).unwrap_or_default();
    assert!(message.contains("orders#cancel") && message.contains("agents.call.change"), "{}", said(&refused));
    let allowed = run(tests, &[ORDERS], &["--profile", "ops"]).await;
    assert_eq!(allowed.status.code(), Some(0), "{}", said(&allowed));
    assert!(!warned(&allowed).contains(&"V5155".to_owned()), "{}", said(&allowed));
}
