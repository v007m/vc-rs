//! `type: jsonrpc` apis (D1142-D1145) against the demo's `POST /rpc`: a `result` answer passes and
//! saves, an `error` answer fails with V5139 unless `expect.error` judges it, an `error` check on
//! a `result` answer fails, and a cleanup is held back when the call is answered with an error.

use std::net::{Ipv4Addr, SocketAddr};
use std::process::Output;

use crate::{CONFIG, Project, said};

/// `rpc#getUser` (`users.get` with `${var.userId}`), `rpc#createUser` (`users.create`, its
/// cleanup `rpc#removeUser`) and `rpc#removeUser` (`users.remove`, which the demo does not have).
const APIS: &str = "\
type: jsonrpc
baseUrl: ${var.baseUrl}
jsonrpc:
  path: /rpc
apis:
  - id: getUser
    vars: {userId: '1'}
    jsonrpc:
      method: users.get
      params: {id: '${var.userId}'}
  - id: createUser
    jsonrpc:
      method: users.create
      params: {name: Someone, email: someone@example.com}
    save: {userId: '${response.body.result.id}'}
    cleanup:
      call: removeUser
  - id: removeUser
    vars: {userId: '0'}
    jsonrpc:
      method: users.remove
      params: {id: '${var.userId}'}
    expect:
      error: {code: -32601}
";

/// Runs `tests` against a demo of its own.
async fn run(tests: &str) -> Output {
    run_with(APIS, tests).await
}

/// Runs `tests` over `apis` against a demo of its own.
async fn run_with(apis: &str, tests: &str) -> Output {
    let listener = tokio::net::TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, vc_demo::router()).await });
    let files = [CONFIG, ("services/rpc/rpc.api.yaml", apis), ("services/rpc/users.test.yaml", tests)];
    let output = Project::new(&files).run(&base, &[]).output().unwrap();
    server.abort();
    output
}

#[tokio::test(flavor = "multi_thread")]
async fn a_result_answer_passes_and_is_read_from_the_raw_body() {
    let tests = "tests:\n  - id: getsAda\n    call: rpc#getUser\n    expect:\n      body:\n        match:\n          \
                 result.name: Ada Lovelace\n          jsonrpc: '2.0'\n";
    let output = run(tests).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_answer_fails_with_v5139_naming_its_code_and_message() {
    let tests = "tests:\n  - id: getsNobody\n    call: rpc#getUser\n    vars: {userId: '0'}\n";
    let output = run(tests).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("V5139") && shown.contains("-32001 No such user"), "{shown}");
    assert!(shown.contains("check it with `expect.error`"), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn expect_error_matches_part_of_the_error_and_fails_on_a_result() {
    let partial = "tests:\n  - id: reportsMissingUser\n    call: rpc#getUser\n    vars: {userId: '0'}\n    expect:\n      \
                   error:\n        code: -32001\n        message: {$contains: user}\n";
    let output = run(partial).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let wrong = partial.replace("-32001", "-32601");
    let output = run(&wrong).await;
    assert!(output.status.code() == Some(1) && said(&output).contains("expected -32601"), "{}", said(&output));
    let on_result = partial.replace("{userId: '0'}", "{userId: '1'}");
    let output = run(&on_result).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(1), "{shown}");
    assert!(shown.contains("the answer has a `result`, not an `error`"), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_created_user_passes_and_an_unknown_methods_error_is_judged_by_expect_error() {
    let tests =
        "tests:\n  - id: createsUser\n    call: rpc#createUser\n  - id: removesNobody\n    call: rpc#removeUser\n";
    let output = run(tests).await;
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "{shown}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cleanup_runs_after_a_result_answer_and_is_held_back_after_an_error_answer() {
    let apis = APIS.replace("error: {code: -32601}", "error: {code: 7}");
    let tests = "tests:\n  - id: createsUser\n    call: rpc#createUser\n";
    let output = run_with(&apis, tests).await;
    let ran = "cleanup call rpc#removeUser (instance 1) failed: expect.error.code: expected 7, got -32601";
    assert!(output.status.code() == Some(0) && said(&output).contains(ran), "{}", said(&output));
    let refused = "tests:\n  - id: refusesUser\n    call: rpc#createUser\n    expect:\n      error: {code: -32602}\n";
    let output = run_with(&apis.replace(", email: someone@example.com", ""), refused).await;
    assert!(output.status.code() == Some(0) && !said(&output).contains("V5107"), "{}", said(&output));
}
