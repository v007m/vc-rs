use std::sync::Arc;

use vc_interfaces::{Approvals as _, Verdict};
use vc_model::{Access, ActionId, ActionKind, AgentPolicy, BodySpec, CallAccess, Effect, Method, Program, Protocol};
use vc_testkit::{FakeVcs, MemoryApprovals, MemoryHistory, MemorySources};

use super::effects::{EFFECTS, effects_by};
use super::sends::{SENDS, sends_by};
use super::{call_reach, plan_reach};
use crate::plan::Extra;
use crate::policy::{AgentCall, Permission, judge};
use crate::sample::builder;
use crate::{Engine, EngineError, PlanRequest, RunRequest, SelectRequest, interrupts};

const CONFIG: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n  - id: staging\n    agents: {run: allow, call: {read: allow, change: ask, delete: ask}}\n  - id: bare\n",
);
const USERS: (&str, &[u8]) = (
    "services/users/users.api.yaml",
    b"baseUrl: ${var.baseUrl}\napis:\n  - id: list\n    path: /users\n  - id: create\n    method: POST\n    path: /users\n    cleanup: {call: remove, vars: {userId: '${response.body.id}'}}\n  - id: remove\n    method: DELETE\n    path: /users/${var.userId}\n    vars: {userId: 0}\n  - id: touch\n    method: PATCH\n    path: /users\n",
);
const FLOW: (&str, &[u8]) = (
    "services/users/flow.test.yaml",
    b"beforeEach:\n  - call: users#touch\ntests:\n  - id: createsUser\n    call: users#create\n  - id: reusesCreate\n    steps:\n      - test: users.flow#createsUser\n      - call: users#list\n",
);

const SEED: (&str, &[u8]) = (
    "services/users/seed.test.yaml",
    b"tests:\n  - id: seedsUsers\n    steps:\n      - command: echo seeded\n      - call: users#list\n",
);

/// A project whose `users#me` signs in with the `flow` auth `login`, which sends a `PUT` and a
/// `POST`.
const LOGIN: [(&str, &[u8]); 3] = [
    (
        "vibranium.config.yaml",
        b"syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\nauth:\n  - id: login\n    type: flow\n    requests:\n      - id: token\n        method: PUT\n        url: http://id/login\n      - id: confirm\n        method: POST\n        url: http://id/confirm\n    apply:\n      headers: {authorization: 'Bearer x'}\n",
    ),
    ("services/users/users.api.yaml", b"baseUrl: ${var.baseUrl}\napis:\n  - id: me\n    path: /me\n    auth: login\n"),
    ("services/users/me.test.yaml", b"tests:\n  - id: readsMe\n    call: users#me\n"),
];

fn engine(queue: &MemoryApprovals) -> Engine {
    engine_over(&[CONFIG, USERS, FLOW, SEED], queue)
}

fn engine_over(files: &[(&str, &[u8])], queue: &MemoryApprovals) -> Engine {
    builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(files)))
        .history(Arc::new(MemoryHistory::new()), Arc::new(MemoryHistory::new()))
        .approvals(Arc::new(queue.clone()), Arc::new(queue.clone()))
        .build()
        .unwrap()
}

fn agent_run(profile: &str, ids: &[&str]) -> RunRequest {
    let select = SelectRequest { ids: ids.iter().map(|id| (*id).to_owned()).collect(), ..SelectRequest::default() };
    let plan = PlanRequest { select, profiles: vec![profile.to_owned()], ..PlanRequest::default() };
    RunRequest { plan, agent: Some("claude".to_owned()), ..RunRequest::default() }
}

#[test]
fn a_plan_sends_the_methods_of_every_action_it_reaches_once() {
    let engine = engine(&MemoryApprovals::new());
    let prepared = engine.prepare(&PlanRequest::default(), Extra::default()).unwrap();
    let reached = plan_reach(&prepared.program, &prepared.plan);
    assert_eq!(reached.methods, [Method::Patch, Method::Post, Method::Delete, Method::Get]);
    assert_eq!(reached.code, ["users.seed#seedsUsers: command `echo seeded`"]);
}

#[test]
fn a_command_with_args_shows_each_as_one_shell_word_and_its_dir() {
    let seed: (&str, &[u8]) = (
        "services/users/seed.test.yaml",
        b"tests:\n  - id: seedsUsers\n    steps:\n      - command: {args: [sh, -c, 'echo it''s seeded'], dir: tools}\n",
    );
    let engine = engine_over(&[CONFIG, USERS, seed], &MemoryApprovals::new());
    let prepared = engine.prepare(&PlanRequest::default(), Extra::default()).unwrap();
    let reached = plan_reach(&prepared.program, &prepared.plan);
    assert_eq!(reached.code, ["users.seed#seedsUsers: command `sh -c 'echo it'\\''s seeded'` in `tools`"]);
}

/// The first action that calls the api `id`.
fn calling(program: &Program, id: &str) -> ActionId {
    let calls = |kind: &ActionKind| matches!(kind, ActionKind::Call(api) if program.str(api.sym()) == Some(id));
    let index = program.actions.iter().position(|action| calls(&action.kind)).unwrap();
    ActionId::new(u32::try_from(index).unwrap())
}

#[test]
fn a_call_sends_its_method_then_its_cleanups_unless_kept() {
    let engine = engine(&MemoryApprovals::new());
    let prepared = engine.prepare(&PlanRequest::default(), Extra::default()).unwrap();
    let create = calling(&prepared.program, "users#create");
    let reached = call_reach(&prepared.program, create, false);
    assert_eq!((reached.methods, reached.code), (vec![Method::Post, Method::Delete], Vec::<String>::new()));
    assert_eq!(call_reach(&prepared.program, create, true).methods, [Method::Post]);
}

#[test]
fn a_call_and_a_run_reach_what_the_flow_auth_they_use_sends() {
    let engine = engine_over(&LOGIN, &MemoryApprovals::new());
    let prepared = engine.prepare(&PlanRequest::default(), Extra::default()).unwrap();
    let me = calling(&prepared.program, "users#me");
    for keep in [false, true] {
        let reached = call_reach(&prepared.program, me, keep);
        assert_eq!(reached.methods, [Method::Get, Method::Put, Method::Post]);
        assert_eq!(reached.code, Vec::<String>::new());
    }
    let reached = plan_reach(&prepared.program, &prepared.plan);
    assert_eq!(reached.methods, [Method::Get, Method::Put, Method::Post]);
    assert_eq!(reached.code, Vec::<String>::new());
}

#[tokio::test]
async fn an_agents_run_the_policy_refuses_runs_nothing_and_is_logged() {
    let queue = MemoryApprovals::new();
    let refused = engine(&queue).run(&agent_run("bare", &[]), interrupts().1).await;
    let Err(EngineError::Refused { reason, .. }) = refused else { panic!("{refused:?}") };
    assert_eq!(reason, "bare: agents.run is deny");
    let logged = queue.actions();
    assert_eq!(
        (logged[0].tool.as_str(), logged[0].result.as_str()),
        ("run_tests", "refused: bare: agents.run is deny")
    );
}

#[tokio::test]
async fn an_agents_run_asks_once_for_every_method_its_plan_sends() {
    let queue = MemoryApprovals::answering(Verdict::Deny);
    let refused = engine(&queue).run(&agent_run("staging", &["users.flow#createsUser"]), interrupts().1).await;
    let Err(EngineError::Refused { reason, .. }) = refused else { panic!("{refused:?}") };
    assert_eq!(reason, "request 1 was denied");
    let asked = queue.list(false).unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].request.summary, "run 1 test users.flow#createsUser");
    assert_eq!(asked[0].request.effects, [Effect::Change, Effect::Delete]);
    assert_eq!(asked[0].request.tool, "run_tests");
}

#[tokio::test]
async fn an_agents_run_that_reaches_a_command_asks_and_names_it() {
    let queue = MemoryApprovals::answering(Verdict::Deny);
    let refused = engine(&queue).run(&agent_run("staging", &["users.seed#seedsUsers"]), interrupts().1).await;
    let Err(EngineError::Refused { reason, .. }) = refused else { panic!("{refused:?}") };
    assert_eq!(reason, "request 1 was denied");
    let asked = queue.list(false).unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].request.effects, []);
    let summary = "run 1 test users.seed#seedsUsers; runs users.seed#seedsUsers: command `echo seeded`";
    assert_eq!(asked[0].request.summary, summary);
}

#[tokio::test]
async fn a_persons_run_is_not_gated_even_when_it_runs_code() {
    let queue = MemoryApprovals::new();
    let engine = engine(&queue);
    let request = RunRequest { agent: None, ..agent_run("staging", &["users.seed#seedsUsers"]) };
    let prepared = engine.prepare(&request.plan, Extra::default()).unwrap();
    assert!(engine.run_gate(&request, &prepared).await.unwrap().is_none());
    assert_eq!(queue.list(false).unwrap(), []);
}

#[tokio::test]
async fn an_agents_run_that_fails_before_the_gate_is_logged_and_a_persons_is_not() {
    let queue = MemoryApprovals::new();
    let engine = engine(&queue);
    let failed = engine.run(&agent_run("staging", &["users.flow#nope"]), interrupts().1).await;
    let Err(EngineError::Selection { reason, .. }) = failed else { panic!("{failed:?}") };
    let logged = queue.actions();
    assert_eq!((logged[0].tool.as_str(), logged[0].result.clone()), ("run_tests", format!("failed: {reason}")));
    assert!(logged[0].arguments.contains("users.flow#nope"), "{}", logged[0].arguments);
    let person = RunRequest { agent: None, ..agent_run("staging", &["users.flow#nope"]) };
    assert!(engine.run(&person, interrupts().1).await.is_err());
    assert_eq!(queue.actions().len(), 1);
}

#[tokio::test]
async fn a_gated_call_is_logged_with_how_long_it_took_and_that_it_ran_and_a_refused_one_with_neither() {
    let queue = MemoryApprovals::new();
    let engine = engine(&queue);
    let profiles = vec!["staging".to_owned()];
    let call =
        AgentCall { agent: "claude".into(), tool: "run_tests".into(), profiles, runs: true, ..AgentCall::default() };
    let gated = engine.gated(call.clone()).await.unwrap();
    assert_eq!(gated.0.started_ms, Some(0), "the fixed clock's now");
    engine.settle(Some(gated), true).await.unwrap();
    assert!(engine.gated(AgentCall { profiles: vec!["bare".to_owned()], ..call }).await.is_err());
    let logged = queue.actions();
    assert_eq!((logged[0].result.as_str(), logged[0].took_ms, logged[0].ran), ("ok", Some(0), true));
    assert_eq!((logged[1].took_ms, logged[1].ran), (None, false), "{:?}", logged[1]);
}

#[tokio::test]
async fn a_denied_call_has_no_approve_help() {
    let queue = MemoryApprovals::new();
    let engine = engine(&queue);
    let call = AgentCall {
        agent: "claude".into(),
        tool: "run_tests".into(),
        profiles: vec!["bare".to_owned()],
        runs: true,
        ..AgentCall::default()
    };
    let Err(EngineError::Refused { help: Some(help), .. }) = engine.gated(call).await else { panic!("refused") };
    assert!(help.contains("widen the profile's `agents` block"), "{help}");
    assert!(!help.contains("approve"), "no request exists to approve: {help}");
}

/// One api of each non-HTTP protocol: a socket that only listens and one that sends, a GraphQL
/// mutation, an SSE stream, a gRPC call and a JSON-RPC call.
const PROTOCOLS: [(&str, &str); 7] = [
    (
        "vibranium.config.yaml",
        "syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n  - id: staging\n    agents: {run: allow, call: {read: allow, change: ask}}\n",
    ),
    (
        "services/feed/feed.api.yaml",
        "baseUrl: ${var.baseUrl}\napis:\n  - id: listens\n    type: websocket\n    path: /ws\n    exchange:\n      - receive: {type: close}\n  - id: chats\n    type: websocket\n    path: /ws\n    exchange:\n      - send: hi\n      - receive: {type: close}\n  - id: events\n    type: sse\n    path: /e\n",
    ),
    (
        "services/shop/shop.api.yaml",
        "type: graphql\nbaseUrl: ${var.baseUrl}\ngraphql:\n  path: /graphql\napis:\n  - id: drops\n    graphql: {document: 'mutation { dropAll }'}\n  - id: lists\n    graphql: {document: 'query { orders }'}\n  - id: shorthand\n    graphql: {document: '{ orders }'}\n  - id: picksQuery\n    graphql: {document: 'query Q { orders } mutation M { dropAll }', operationName: Q}\n  - id: picksMutation\n    graphql: {document: 'query Q { orders } mutation M { dropAll }', operationName: M}\n",
    ),
    (
        "services/order/order.api.yaml",
        "type: grpc\nbaseUrl: ${var.baseUrl}\ngrpc:\n  service: orders.v1.OrderService\n  proto: orders/v1/orders.proto\napis:\n  - id: getOrder\n    grpc: {rpc: GetOrder}\n    body: {orderId: x}\n  - id: looksUp\n    effect: read\n    grpc: {rpc: GetOrder}\n    body: {orderId: x}\n  - id: forgets\n    effect: delete\n    grpc: {rpc: GetOrder}\n    body: {orderId: x}\n",
    ),
    (
        "services/rpc/rpc.api.yaml",
        "type: jsonrpc\nbaseUrl: ${var.baseUrl}\njsonrpc:\n  path: /rpc\napis:\n  - id: getUser\n    jsonrpc: {method: users.get}\n  - id: readsUser\n    effect: read\n    jsonrpc: {method: users.get}\n",
    ),
    (
        "services/feed/feed.test.yaml",
        "tests:\n  - id: listens\n    call: feed#listens\n  - id: chats\n    call: feed#chats\n  - id: getsOrder\n    call: order#getOrder\n  - id: looksUpOrder\n    call: order#looksUp\n  - id: forgetsOrder\n    call: order#forgets\n",
    ),
    ("proto/orders/v1/orders.proto", include_str!("../../../bench/mock/proto/orders/v1/orders.proto")),
];

fn protocols() -> Program {
    let files: Vec<(&str, &[u8])> = PROTOCOLS.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let prepared = engine_over(&files, &MemoryApprovals::new()).prepare(&PlanRequest::default(), Extra::default());
    prepared.map_or_else(|error| panic!("{error:?}"), |prepared| (*prepared.program).clone())
}

fn reached_by(program: &Program, api: &str) -> Vec<Method> {
    let found = program.apis.iter().find(|(id, _)| program.str(id.sym()) == Some(api)).map(|(_, api)| api).unwrap();
    sends_by(&SENDS, found).unwrap()
}

#[test]
fn each_protocol_sends_the_methods_its_rule_names() {
    let program = protocols();
    assert_eq!(reached_by(&program, "feed#listens"), [Method::Get]);
    assert_eq!(reached_by(&program, "feed#chats"), [Method::Get, Method::Post], "an exchange send is a POST");
    assert_eq!(reached_by(&program, "feed#events"), [Method::Get]);
    assert_eq!(reached_by(&program, "shop#drops"), [Method::Post], "a GraphQL mutation is a POST");
    assert_eq!(reached_by(&program, "order#getOrder"), [Method::Post], "a gRPC call counts as a POST");
    assert_eq!(reached_by(&program, "rpc#getUser"), [Method::Post], "a JSON-RPC call is a POST");
}

#[test]
fn a_protocol_with_no_rule_is_not_classified_so_the_gate_has_none_to_trust() {
    let program = protocols();
    let order = program.apis.values().find(|api| api.protocol == Protocol::Grpc).unwrap();
    assert_eq!(sends_by(&SENDS[..1], order), None);
}

#[test]
fn an_agent_may_listen_on_a_socket_with_get_alone_but_its_sends_ask() {
    let program = protocols();
    let listens = call_reach(&program, calling(&program, "feed#listens"), true);
    let chats = call_reach(&program, calling(&program, "feed#chats"), true);
    assert_eq!((listens.methods, chats.methods), (vec![Method::Get], vec![Method::Get, Method::Post]));
}

fn effects_of(program: &Program, api: &str) -> Vec<Effect> {
    let found = program.apis.iter().find(|(id, _)| program.str(id.sym()) == Some(api)).map(|(_, api)| api).unwrap();
    effects_by(&EFFECTS, found)
}

#[test]
fn a_graphql_query_reads_and_a_mutation_changes() {
    let program = protocols();
    for read in ["shop#lists", "shop#shorthand", "shop#picksQuery"] {
        assert_eq!(effects_of(&program, read), [Effect::Read], "{read}");
    }
    assert_eq!(effects_of(&program, "shop#drops"), [Effect::Change]);
    assert_eq!(effects_of(&program, "shop#picksMutation"), [Effect::Change]);
}

#[test]
fn a_graphql_document_that_is_not_plainly_a_query_changes() {
    let program = protocols();
    let found =
        program.apis.iter().find(|(id, _)| program.str(id.sym()) == Some("shop#lists")).map(|(_, api)| api).unwrap();
    let with = |document: &str, operation_name: Option<&str>| {
        let mut api = found.clone();
        let BodySpec::Graphql(body) = &mut api.body else { panic!("{:?}", api.body) };
        body.document = document.to_owned();
        body.operation_name = operation_name.map(str::to_owned);
        effects_by(&EFFECTS, &api)
    };
    let both = "query Q { orders } mutation M { dropAll }";
    assert_eq!(with(both, None), [Effect::Change], "several operations and none picked");
    assert_eq!(with(both, Some("Gone")), [Effect::Change], "the operation picked is not there");
    assert_eq!(with(both, Some("Q")), [Effect::Read]);
    assert_eq!(with("subscription { orders }", None), [Effect::Change]);
    assert_eq!(with("{{ nope", None), [Effect::Change], "a document that does not parse");
    assert_eq!(with("", None), [Effect::Change], "a document with no operation");
    let mut other = found.clone();
    other.body = BodySpec::None;
    assert_eq!(effects_by(&EFFECTS, &other), [Effect::Change], "a graphql api with no document");
}

#[test]
fn http_methods_sse_and_sockets_have_their_methods_effects_and_a_grpc_or_jsonrpc_call_changes() {
    let program = protocols();
    assert_eq!(effects_of(&program, "feed#listens"), [Effect::Read]);
    assert_eq!(effects_of(&program, "feed#chats"), [Effect::Read, Effect::Change], "a send changes");
    assert_eq!(effects_of(&program, "feed#events"), [Effect::Read]);
    assert_eq!(effects_of(&program, "order#getOrder"), [Effect::Change]);
    assert_eq!(effects_of(&program, "rpc#getUser"), [Effect::Change], "a JSON-RPC method's effect is not known");
}

#[test]
fn an_apis_own_effect_wins_over_what_its_protocol_says() {
    let program = protocols();
    assert_eq!(effects_of(&program, "order#looksUp"), [Effect::Read]);
    assert_eq!(effects_of(&program, "order#forgets"), [Effect::Delete]);
    assert_eq!(effects_of(&program, "rpc#readsUser"), [Effect::Read]);
    let engine = engine_over(&LOGIN, &MemoryApprovals::new());
    let prepared = engine.prepare(&PlanRequest::default(), Extra::default()).unwrap();
    let reached = call_reach(&prepared.program, calling(&prepared.program, "users#me"), true);
    assert_eq!(reached.effects, [Effect::Read, Effect::Change], "a GET, then the flow auth's PUT and POST");
}

fn judged_for(program: &Program, api: &str, policy: &AgentPolicy) -> Permission {
    let effects = call_reach(program, calling(program, api), true).effects;
    judge(&[("dev", policy)], &AgentCall { effects, ..AgentCall::default() }, "dev".to_owned())
}

#[test]
fn effect_read_on_a_grpc_get_order_is_allowed_under_read_allow_and_change_still_is_not() {
    let program = protocols();
    let reads =
        AgentPolicy { call: CallAccess { read: Access::Allow, ..CallAccess::default() }, ..AgentPolicy::default() };
    assert_eq!(judged_for(&program, "order#looksUp", &reads), Permission::Allow);
    let refused = Permission::Refuse { rule: "dev: agents.call.change is deny".to_owned() };
    assert_eq!(judged_for(&program, "order#getOrder", &reads), refused);
    let deleted = Permission::Refuse { rule: "dev: agents.call.delete is deny".to_owned() };
    assert_eq!(judged_for(&program, "order#forgets", &reads), deleted);
}

#[test]
fn an_unclassified_protocol_is_a_change_and_runs_code_so_it_always_asks() {
    let program = protocols();
    let order = program.apis.values().find(|api| api.protocol == Protocol::Grpc && api.effect.is_none()).unwrap();
    assert_eq!(effects_by(&EFFECTS[..1], order), [Effect::Change]);
    let trusting = AgentPolicy {
        run: Access::Allow,
        write: Access::Allow,
        call: CallAccess { read: Access::Allow, change: Access::Allow, delete: Access::Allow },
    };
    let call = AgentCall {
        effects: vec![Effect::Change],
        code: vec!["a `grpc` api that no rule classifies".to_owned()],
        ..AgentCall::default()
    };
    assert!(matches!(judge(&[("dev", &trusting)], &call, "dev".to_owned()), Permission::Ask { .. }));
}
