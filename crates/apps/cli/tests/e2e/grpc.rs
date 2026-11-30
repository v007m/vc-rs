//! `grpc` apis against the mock's `orders.v1.OrderService` over the real HTTP/2 transport (#94
//! stage 4, D824, D825): the JSON body encoded by the rpc's descriptors, the reply decoded back,
//! `expect.status` and `saveOn` read as gRPC codes, and the status message and trailers.

use std::process::Output;

use vc_mock_server::{MockHandle, MockServer};

use crate::{Project, STREAM_CONFIG, said};

/// The mock's own `.proto`, under the project's default `proto` root.
const PROTO: (&str, &str) =
    ("proto/orders/v1/orders.proto", include_str!("../../../../../bench/mock/proto/orders/v1/orders.proto"));

/// `orders#getOrder`, which reads the order `orderId` names.
const ORDERS: (&str, &str) = (
    "services/orders/orders.api.yaml",
    concat!(
        "type: grpc\nbaseUrl: ${var.baseUrl}\ngrpc:\n  service: orders.v1.OrderService\n",
        "  proto: orders/v1/orders.proto\napis:\n",
        "  - id: getOrder\n    rpc: GetOrder\n    timeout: 5s\n    vars: {orderId: o-1}\n",
        "    body: {orderId: '${var.orderId}'}\n",
        "  - id: findOrder\n    rpc: GetOrder\n    timeout: 5s\n    vars: {orderId: o-1}\n",
        "    body: {orderId: '${var.orderId}'}\n    save: {orderState: '${response.body.state}'}\n",
    ),
);

/// Runs `tests` against the mock, its base URL with `scheme`, with `args`.
async fn run(tests: &str, scheme: &str, args: &[&str]) -> (Output, MockHandle) {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[STREAM_CONFIG, PROTO, ORDERS, ("services/orders/reads.test.yaml", tests)]);
    let base = server.base_url().replacen("http", scheme, 1);
    let output = project.run(&base, args).output().unwrap();
    (output, server)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grpc_call_sends_its_json_body_as_protobuf_and_reads_the_reply_as_json() {
    let tests = concat!(
        "tests:\n  - id: readsAShippedOrder\n    call: orders#getOrder\n",
        "    expect:\n      status: OK\n      body: {match: {id: o-1, state: SHIPPED, totalCents: '1999'}}\n",
        "      cel:\n        tells why: 'response.statusMessage == \"\"'\n",
        "        trails: \"response.trailers['x-request-id'] == 'mock-request-1'\"\n",
        "  - id: showsEveryFieldOfTheReply\n    call: orders#getOrder\n    vars: {orderId: o-2}\n",
        "    expect:\n      status: 0\n      body: {equals: {id: o-2, state: PACKED, totalCents: '500'}}\n",
    );
    let (output, server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/GetOrder"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grpc_error_is_its_status_by_name_with_its_message() {
    let tests = concat!(
        "tests:\n  - id: reportsAMissingOrder\n    call: orders#getOrder\n    vars: {orderId: o-9}\n",
        "    expect:\n      status: NOT_FOUND\n      body: {equals: null}\n",
        "      cel:\n        says: 'response.statusMessage == \"order o-9 not found\"'\n",
    );
    let (output, _server) = run(tests, "grpc", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grpc_call_fails_its_default_status_check_on_a_non_ok_code() {
    let tests = "tests:\n  - id: readsAMissingOrder\n    call: orders#getOrder\n    vars: {orderId: o-9}\n";
    let (output, _server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let said = said(&output);
    assert!(said.contains("NOT_FOUND") && said.contains("OK"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_that_is_not_the_input_message_fails_before_sending() {
    let tests = concat!(
        "tests:\n  - id: sendsAnUnknownField\n    call: orders#getOrder\n",
        "    body: {orderId: o-1, colour: '${var.orderId}'}\n",
    );
    let (output, server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(said(&output).contains("orders.v1.GetOrderRequest"), "{}", said(&output));
    assert_eq!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/GetOrder"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_api_save_runs_on_the_ok_code_its_default_save_on_names() {
    let tests = concat!(
        "tests:\n  - id: carriesTheStateOn\n    steps:\n      - call: orders#findOrder\n",
        "      - call: orders#getOrder\n        expect:\n          cel:\n",
        "            saved: 'var.orderState == \"SHIPPED\"'\n",
    );
    let (output, _server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}
