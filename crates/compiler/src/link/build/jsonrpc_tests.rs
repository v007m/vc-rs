use vc_diagnostics::Code;
use vc_model::{
    Api, BodySpec, CheckKind, ContentHash, JsonrpcBody, Matcher, Method, Part, Program, Protocol, Segment, SourceFile,
    SourcePath, TemplateValue, TestBody,
};

use crate::{CompileInput, Compiled};

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x', userId: '1'}\nprofiles:\n  - id: dev\n    \
                      default: true\n";

/// A `jsonrpc` file: its own `jsonrpc.path`, an api that sets its own `path`, a list of params,
/// and an `http` api with its own `path`.
const APIS: &str = "\
baseUrl: ${var.apiUrl}
type: jsonrpc
jsonrpc:
  path: /rpc
apis:
  - id: getUser
    jsonrpc:
      method: users.get
      params: {id: '${var.userId}', limit: 2}
  - id: add
    path: /math
    jsonrpc:
      method: math.add
      params: [1, 2]
  - id: ping
    jsonrpc:
      method: system.ping
  - id: batch
    type: http
    method: POST
    path: /rpc
    body: [{jsonrpc: '2.0', method: system.ping, id: 1}]
";

/// Tests that call the apis, so the linker checks them from a call.
const TESTS: &str = "tests:\n  - id: getsUser\n    call: rpc#getUser\n  - id: adds\n    call: rpc#add\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn compile_with(apis: &str, tests: &str) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/rpc/rpc.api.yaml", apis),
        file("services/rpc/calls.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

fn compile(apis: &str) -> Compiled {
    compile_with(apis, TESTS)
}

fn compiled(apis: &str) -> std::sync::Arc<Program> {
    let compiled = compile(apis);
    assert_eq!(compiled.diagnostics.iter().count(), 0, "{:?}", compiled.diagnostics);
    compiled.program.unwrap()
}

fn api<'p>(program: &'p Program, id: &str) -> &'p Api {
    program.apis.values().find(|api| program.str(api.id.sym()) == Some(&format!("rpc#{id}"))).unwrap()
}

fn path(api: &Api) -> &str {
    let [Part::Literal(path)] = api.path.parts.as_slice() else { panic!("{:?}", api.path) };
    path
}

fn body(api: &Api) -> &JsonrpcBody {
    let BodySpec::Jsonrpc(body) = &api.body else { panic!("{:?}", api.body) };
    body
}

/// Each diagnostic's code and message.
fn codes(compiled: &Compiled) -> Vec<(Code, &str)> {
    compiled.diagnostics.iter().map(|found| (found.code, found.message.as_str())).collect()
}

#[test]
fn a_jsonrpc_api_posts_its_method_and_templated_params() {
    let program = compiled(APIS);
    let get = api(&program, "getUser");
    assert_eq!((get.protocol, get.method), (Protocol::Jsonrpc, Method::Post));
    assert_eq!(body(get).method, "users.get");
    let Some(TemplateValue::Map(params)) = &body(get).params else { panic!("{:?}", body(get).params) };
    assert!(matches!(&params["id"], TemplateValue::String(id) if id.single_ref().is_some()), "{params:?}");
    assert!(matches!(&params["limit"], TemplateValue::Number(limit) if limit.as_u64() == Some(2)));
}

#[test]
fn params_may_be_a_list_and_are_left_out_when_unset() {
    let program = compiled(APIS);
    assert!(matches!(&body(api(&program, "add")).params, Some(TemplateValue::List(items)) if items.len() == 2));
    assert_eq!(body(api(&program, "ping")).params, None, "unset params are left out");
}

#[test]
fn the_path_is_the_apis_own_else_the_files_jsonrpc_path_else_slash() {
    let program = compiled(APIS);
    assert_eq!((path(api(&program, "getUser")), path(api(&program, "add"))), ("/rpc", "/math"));
    let bare = APIS.replace("jsonrpc:\n  path: /rpc\n", "");
    assert_eq!(path(api(&compiled(&bare), "getUser")), "/");
}

#[test]
fn an_http_api_in_a_jsonrpc_file_stays_http_and_does_not_read_the_files_block() {
    let program = compiled(APIS);
    let batch = api(&program, "batch");
    assert_eq!((batch.protocol, batch.method, path(batch)), (Protocol::Http, Method::Post, "/rpc"));
    assert!(matches!(batch.body, BodySpec::Json(_)), "a batch is a plain `http` api (D1146)");
    let pathless = compile(&APIS.replace("    path: /rpc\n    body", "    body"));
    assert_eq!(codes(&pathless).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V1005], "it needs a path");
}

#[test]
fn the_method_is_sent_as_written_never_as_a_template() {
    let program = compiled(&APIS.replace("method: system.ping", "method: 'sys.${var.nope}'"));
    assert_eq!(body(api(&program, "ping")).method, "sys.${var.nope}");
}

#[test]
fn a_missing_method_is_v1005() {
    for (apis, what) in [
        (APIS.replace("    jsonrpc:\n      method: system.ping\n", "    path: /x\n"), "no block"),
        (APIS.replace("      method: system.ping\n", "      params: [1]\n"), "a block without one"),
    ] {
        let compiled = compile(&apis);
        let found: Vec<_> = codes(&compiled).into_iter().map(|(code, _)| code).collect();
        assert_eq!(found, [Code::V1005], "{what}: {:?}", compiled.diagnostics);
    }
}

#[test]
fn a_method_or_body_on_the_api_or_a_body_on_a_call_is_v2213() {
    let apis =
        APIS.replace("      method: system.ping\n", "      method: system.ping\n    method: GET\n    body: {a: 1}\n");
    let compiled = compile(&apis);
    let messages: Vec<_> = codes(&compiled).into_iter().filter(|(code, _)| *code == Code::V2213).collect();
    let expected = ["`method` does not apply to a `jsonrpc` api", "`body` does not apply to a `jsonrpc` api"];
    assert_eq!(messages.iter().map(|(_, message)| *message).collect::<Vec<_>>(), expected);
    let tests = "tests:\n  - id: getsUser\n    call: rpc#getUser\n    body: {a: 1}\n";
    let called = compile_with(APIS, tests);
    assert_eq!(codes(&called).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V2213], "a call's body");
}

#[test]
fn expect_error_is_a_check_per_path_and_errors_is_v2213() {
    let tests = "tests:\n  - id: getsUser\n    call: rpc#getUser\n    expect:\n      error:\n        code: -32001\n        \
                 data.id: {$exists: true}\n";
    let compiled = compile_with(APIS, tests);
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let test = program.tests.values().next().unwrap();
    let TestBody::Call(call) = test.body else { panic!("{:?}", test.body) };
    let call = &program.actions[usize::try_from(call.index()).unwrap()];
    let checks: Vec<_> = call.expect.checks.iter().filter(|check| check.kind == CheckKind::Error).collect();
    let [code, data] = checks.as_slice() else { panic!("{:?}", call.expect) };
    let keys = |check: &vc_model::Check| check.target.clone().unwrap().segments;
    assert_eq!(keys(code), [Segment::Key("code".to_owned())]);
    assert_eq!(keys(data), [Segment::Key("data".to_owned()), Segment::Key("id".to_owned())]);
    assert!(matches!(code.matcher, Matcher::Equals(_)) && matches!(data.matcher, Matcher::All(_)));
    let none =
        tests.replace("error:", "errors: []").replace("        code: -32001\n        data.id: {$exists: true}\n", "");
    let errors = compile_with(APIS, &none);
    let found: Vec<_> = codes(&errors).into_iter().map(|(code, _)| code).collect();
    assert_eq!(found, [Code::V2213], "`errors` is graphql's: {:?}", errors.diagnostics);
}

#[test]
fn expect_error_on_an_http_or_graphql_api_and_a_jsonrpc_block_on_an_http_api_are_v2213() {
    let http = "apis:\n  - id: get\n    path: /x\n    jsonrpc: {method: a}\n    expect: {error: {code: 1}}\n";
    let graphql =
        "type: graphql\napis:\n  - id: me\n    graphql: {document: '{ me }'}\n    expect: {error: {code: 1}}\n";
    for apis in [http, graphql] {
        let compiled = compile_with(apis, "tests: []\n");
        let stray: Vec<_> = codes(&compiled).into_iter().filter(|(code, _)| *code == Code::V2213).collect();
        assert!(!stray.is_empty() && stray.iter().any(|(_, message)| message.contains("`error`")), "{apis}: {stray:?}");
    }
}

#[test]
fn a_jsonrpc_block_on_a_file_of_another_type_is_v2213() {
    let apis = "jsonrpc:\n  path: /rpc\napis:\n  - id: get\n    path: /x\n";
    let compiled = compile_with(apis, "tests: []\n");
    let found: Vec<_> = codes(&compiled).into_iter().map(|(code, _)| code).collect();
    assert_eq!(found, [Code::V2213], "{:?}", compiled.diagnostics);
}
