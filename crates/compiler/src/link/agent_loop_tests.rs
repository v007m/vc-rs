//! `loop` and `tools` (D1350, D1357, D1367, D1375): what a looped call is built into, and each
//! diagnostic of where they fit, with real YAML.

use vc_diagnostics::Code;
use vc_model::{Action, ActionKind, AgentLoop, Namespace, Part, Program, TemplateValue, ToolKind, ToolSource};

use crate::testing::{file, spots};
use crate::{CompileInput, Compiled};

/// A config whose `test` profile lets a loop's `call:` tools change data.
const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n    agents: {call: {read: allow, change: allow}}\n";

/// An agent api that declares three tools and answers each by default, and two more apis.
const APIS: &str = "\
baseUrl: ${var.apiUrl}
ai: {format: openai-chat}
tools:
  searchPolicy: Refunds reach the card in 5 days.
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    body:
      model: m
      messages: [{role: user, content: hi}]
      tools:
        - {type: function, function: {name: lookupOrder}}
        - {type: function, function: {name: cancelOrder}}
        - {type: function, function: {name: searchPolicy}}
    tools:
      lookupOrder: {result: {status: unknown}}
      cancelOrder: {error: not here}
  - id: cancel
    method: POST
    path: /orders/${var.orderId}/cancel
    vars: {orderId: x}
  - id: plain
    method: POST
    path: /plain
    ai: false
";

const ORDER: &str = "{\"orderId\": \"4411\", \"status\": \"processing\"}";

/// The project, with `config`, the api file, `tests` and the data file `tools/order.json`.
fn compile(config: &str, apis: &str, tests: &str) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/feed/feed.api.yaml", apis),
        file("services/feed/live.test.yaml", tests),
        file("services/feed/tools/order.json", ORDER),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

/// One test whose one step is `step`, indented under `steps:`.
fn step(step: &str) -> String {
    format!("tests:\n  - id: talks\n    steps:\n      - {}\n", step.replace('\n', "\n        "))
}

fn codes(compiled: &Compiled) -> Vec<Code> {
    spots(compiled).into_iter().map(|(code, ..)| code).collect()
}

/// The looped action of `program` and its loop.
fn looped(program: &Program) -> (&Action, &AgentLoop) {
    program.actions.iter().find_map(|action| Some((action, action.agent_loop.as_deref()?))).unwrap()
}

#[test]
fn a_loop_merges_the_files_the_apis_and_its_own_tools_by_name() {
    let tests = step(
        "call: feed#agent\nloop: {max: 8, until: {ai: {text: {$contains: done}}}}\ntools:\n  lookupOrder: {$file: tools/order.json}\n  cancelOrder:\n    call: feed#cancel\n    vars: {orderId: '${tool.args.orderId}'}\n  refund: [{ok: false}, {ok: true}]\n  escalate: {error: 'no agent free'}",
    );
    let compiled = compile(CONFIG, APIS, &tests);
    assert_eq!(codes(&compiled), [Code::V4027, Code::V4027], "`refund` and `escalate` are not declared");
    let program = compiled.program.unwrap();
    let (action, agent_loop) = looped(&program);
    assert!(matches!(action.kind, ActionKind::Call(_)));
    assert_eq!((agent_loop.max, agent_loop.until.is_some()), (8, true));
    let names: Vec<&str> = agent_loop.tools.keys().map(String::as_str).collect();
    assert_eq!(names, ["searchPolicy", "lookupOrder", "cancelOrder", "refund", "escalate"]);
    let kinds: Vec<ToolKind> = agent_loop.tools.values().map(|tool| tool.source.kind()).collect();
    assert_eq!(kinds, [ToolKind::Result, ToolKind::Result, ToolKind::Call, ToolKind::Result, ToolKind::Error]);
    let ToolSource::Result(TemplateValue::Map(order)) = &agent_loop.tools["lookupOrder"].source else { panic!() };
    assert_eq!(order.keys().collect::<Vec<_>>(), ["orderId", "status"], "the step's file result replaces the api's");
}

#[test]
fn a_call_tool_is_an_action_of_its_own_answered_with_the_response_body() {
    let tests = step(
        "call: feed#agent\nloop: {}\ntools:\n  cancelOrder: {call: feed#cancel, vars: {orderId: '${tool.args.orderId}'}}",
    );
    let compiled = compile(CONFIG, APIS, &tests);
    let program = compiled.program.unwrap();
    let (action, agent_loop) = looped(&program);
    assert_eq!(agent_loop.max, 10, "the default");
    let ToolSource::Call(call) = &agent_loop.tools["cancelOrder"].source else { panic!() };
    let tool = &program.actions[usize::try_from(call.action.index()).unwrap()];
    let ActionKind::Call(api) = tool.kind else { panic!("{:?}", tool.kind) };
    assert_eq!(program.str(api.sym()), Some("feed#cancel"));
    assert_eq!((tool.owner, tool.vars.values.len()), (action.owner, 1));
    let TemplateValue::String(result) = &call.result else { panic!() };
    let [Part::Ref(reference)] = result.parts.as_slice() else { panic!() };
    assert_eq!(reference.ns, Namespace::Response);
}

#[test]
fn tools_without_a_loop_are_v2211_with_a_fix_that_adds_one() {
    let compiled = compile(CONFIG, APIS, &step("call: feed#agent\ntools:\n  lookupOrder: shipped"));
    assert_eq!(codes(&compiled), [Code::V2211]);
    let fix = &compiled.diagnostics.iter().next().unwrap().fixes[0];
    assert_eq!(fix.edits[0].new_text, "loop: {max: 10}\n        ");
}

#[test]
fn a_loop_excludes_poll_and_cache_each_with_a_fix_that_drops_it() {
    let poll = step("call: feed#agent\nloop: {}\npoll: {until: {status: 200}, every: 1s, timeout: 5s}");
    assert_eq!(codes(&compile(CONFIG, APIS, &poll)), [Code::V2214]);
    let cache = compile(CONFIG, APIS, &step("call: feed#agent\nloop: {}\ncache: 1h"));
    assert_eq!(codes(&cache), [Code::V2224]);
    assert_eq!(cache.diagnostics.iter().next().unwrap().fixes.len(), 1);
}

#[test]
fn a_loop_needs_an_api_that_converses_with_a_json_body() {
    let plain = compile(CONFIG, APIS, &step("call: feed#plain\nloop: {}"));
    assert_eq!(codes(&plain), [Code::V2224], "no `ai` block");
    let custom = APIS.replace("ai: {format: openai-chat}", "ai: {format: custom, paths: {text: /out}}");
    assert_eq!(codes(&compile(CONFIG, &custom, &step("call: feed#agent\nloop: {}"))), [Code::V2224]);
    let text = compile(CONFIG, APIS, &step("call: feed#agent\nloop: {}\nbody: hello"));
    assert_eq!(codes(&text), [Code::V2224], "a text body");
    let file = compile(CONFIG, APIS, &step("call: feed#agent\nloop: {}\nbody: {$file: tools/order.json}"));
    assert_eq!(codes(&file), [Code::V2224], "a `$file` body");
}

#[test]
fn loop_and_tools_apply_only_to_a_call() {
    let command = compile(CONFIG, APIS, &step("command: echo hi\nloop: {}\ntools: {a: b}"));
    assert_eq!(codes(&command), [Code::V2213, Code::V2213]);
    let beside = "tests:\n  - id: talks\n    loop: {}\n    steps:\n      - call: feed#plain\n";
    assert_eq!(codes(&compile(CONFIG, APIS, beside)), [Code::V2211]);
}

#[test]
fn loop_reads_need_a_loop_and_until_takes_no_scores() {
    let reads = step("call: feed#agent\nexpect: {ai: {loop.stopped: answered}}\nsave: {turns: '${response.ai.turns}'}");
    assert_eq!(codes(&compile(CONFIG, APIS, &reads)), [Code::V2213, Code::V2213]);
    let scores = step("call: feed#agent\nloop: {until: {scores: {s: {scorer: match, value: x}}}}");
    assert!(codes(&compile(CONFIG, APIS, &scores)).contains(&Code::V2213));
}

#[test]
fn the_tool_root_is_read_only_inside_a_tools_entry() {
    let outside = step("call: feed#agent\nloop: {}\nvars: {who: '${tool.name}'}");
    assert_eq!(codes(&compile(CONFIG, APIS, &outside)), [Code::V2105]);
    let inside = step(
        "call: feed#agent\nloop: {}\ntools:\n  lookupOrder: {result: {id: '${tool.args.orderId}', n: '${tool.calls}'}}",
    );
    assert_eq!(codes(&compile(CONFIG, APIS, &inside)), Vec::<Code>::new());
}

#[test]
fn a_tools_entry_is_one_form_with_a_tool_name() {
    let entry =
        |tools: &str| codes(&compile(CONFIG, APIS, &step(&format!("call: feed#agent\nloop: {{}}\ntools:\n  {tools}"))));
    assert_eq!(entry("lookupOrder: {}"), [Code::V2224], "no form");
    assert_eq!(entry("lookupOrder: {result: a, error: b}"), [Code::V2224], "two forms");
    assert_eq!(entry("lookupOrder: {result: a, vars: {x: 1}}"), [Code::V2224], "vars without call");
    assert_eq!(entry("lookupOrder: {status: shipped}"), [Code::V1004], "a map result goes under `result`");
    assert_eq!(entry("'look up': {result: a}"), [Code::V2224], "a name a model cannot call");
}

#[test]
fn a_loop_answers_at_most_64_tools() {
    let many: Vec<String> = (0..65).map(|n| format!("t{n}: x")).collect();
    let tests = step(&format!("call: feed#agent\nloop: {{}}\ntools: {{{}}}", many.join(", ")));
    assert!(codes(&compile(CONFIG, APIS, &tests)).contains(&Code::V2224));
}

#[test]
fn a_call_tool_names_a_project_api_that_is_not_the_loop_or_a_stream() {
    let tool = |call: &str| {
        codes(&compile(
            CONFIG,
            APIS,
            &step(&format!("call: feed#agent\nloop: {{}}\ntools:\n  cancelOrder: {{call: {call}}}")),
        ))
    };
    assert_eq!(tool("'${var.api}'"), [Code::V2302]);
    assert_eq!(tool("feed#nope"), [Code::V2003]);
    assert_eq!(tool("feed#agent"), [Code::V2224], "the looped api");
    let streams = APIS.replace("  - id: plain\n", "  - id: plain\n    type: sse\n");
    let compiled =
        compile(CONFIG, &streams, &step("call: feed#agent\nloop: {}\ntools:\n  cancelOrder: {call: feed#plain}"));
    assert_eq!(codes(&compiled), [Code::V2224], "a stream");
}

#[test]
fn a_var_set_from_the_models_arguments_may_not_reach_the_host_or_auth() {
    let apis = APIS.replace("    path: /plain\n", "    path: ${var.host}/plain\n");
    let tests = step(
        "call: feed#agent\nloop: {}\ntools:\n  cancelOrder: {call: feed#plain, vars: {host: '${tool.args.host}'}}",
    );
    assert_eq!(codes(&compile(CONFIG, &apis, &tests)), [Code::V2224]);
    let path = step(
        "call: feed#agent\nloop: {}\ntools:\n  cancelOrder: {call: feed#cancel, vars: {orderId: '${tool.args.orderId}'}}",
    );
    assert_eq!(codes(&compile(CONFIG, APIS, &path)), Vec::<Code>::new(), "a path segment is encoded");
}

#[test]
fn a_call_tool_that_changes_needs_a_profile_that_allows_it() {
    let config = CONFIG.replace("    agents: {call: {read: allow, change: allow}}\n", "");
    let tests = step("call: feed#agent\nloop: {}\ntools:\n  cancelOrder: {call: feed#cancel}");
    let compiled = compile(&config, APIS, &tests);
    assert_eq!(codes(&compiled), [Code::V4027]);
    assert!(compiled.diagnostics.iter().next().unwrap().message.contains("agents.call.change"));
    assert_eq!(codes(&compile(CONFIG, APIS, &tests)), Vec::<Code>::new());
}

#[test]
fn a_declared_tool_with_no_answer_warns_unless_the_tools_are_a_template() {
    let apis = APIS.replace("      lookupOrder: {result: {status: unknown}}\n", "      other: x\n");
    let tests = step("call: feed#agent\nloop: {}");
    let found = compile(CONFIG, &apis, &tests);
    assert_eq!(codes(&found), [Code::V4027, Code::V4027], "lookupOrder unanswered, other undeclared");
    let templated = apis.replace(
        "      tools:\n        - {type: function, function: {name: lookupOrder}}\n        - {type: function, function: {name: cancelOrder}}\n        - {type: function, function: {name: searchPolicy}}\n",
        "      tools: ${var.tools}\n    vars: {tools: []}\n",
    );
    assert_eq!(codes(&compile(CONFIG, &templated, &tests)), Vec::<Code>::new());
}
