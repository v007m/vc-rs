//! `grpc.reflection: true` against the mock (#94 stage 6, D836–D839): the run asks the server's
//! `grpc.reflection.v1` for the service's descriptors once, then calls as with a `.proto`; a server
//! without reflection is V5136, and an rpc the reflected service lacks is V5135.

use std::process::Output;

use vc_mock_server::{MockHandle, MockServer};

use crate::{Project, STREAM_CONFIG, said};

/// The mock's reflection route, as its stats count it.
const REFLECTION: &str = "POST /grpc.reflection.v1.ServerReflection/ServerReflectionInfo";

/// `orders#getOrder` and `orders#watchOrder`, their descriptors read from the server, and
/// `orders#listOrders`, an rpc the service does not have.
const ORDERS: (&str, &str) = (
    "services/orders/orders.api.yaml",
    concat!(
        "type: grpc\nbaseUrl: ${var.baseUrl}\ngrpc:\n  service: orders.v1.OrderService\n",
        "  reflection: true\napis:\n",
        "  - id: getOrder\n    grpc: {rpc: GetOrder}\n    timeout: 5s\n    body: {orderId: o-1}\n",
        "  - id: watchOrder\n    grpc: {rpc: WatchOrder}\n    timeout: 5s\n    body: {orderId: o-2}\n",
        "  - id: listOrders\n    grpc: {rpc: ListOrders}\n    timeout: 5s\n",
    ),
);

/// Runs `tests` against the mock under the base path `path`.
async fn run(tests: &str, path: &str) -> (Output, MockHandle) {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[STREAM_CONFIG, ORDERS, ("services/orders/reads.test.yaml", tests)]);
    let output = project.run(&format!("{}{path}", server.base_url()), &[]).output().unwrap();
    (output, server)
}

#[tokio::test(flavor = "multi_thread")]
async fn reflected_calls_ask_the_server_once_and_then_read_like_compiled_ones() {
    let tests = concat!(
        "tests:\n  - id: readsAShippedOrder\n    call: orders#getOrder\n",
        "    expect:\n      body: {match: {id: o-1, state: SHIPPED, totalCents: '1999'}}\n",
        "  - id: watchesAnOrderPack\n    call: orders#watchOrder\n    exchange:\n",
        "      - receive: {data: {match: {state: PACKED}}}\n",
    );
    let (output, server) = run(tests, "").await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count(REFLECTION), 1, "one reflection for the service per run");
    assert_eq!(stats.count("POST /orders.v1.OrderService/GetOrder"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_without_reflection_fails_each_call_with_v5136() {
    let tests = "tests:\n  - id: readsAnOrder\n    call: orders#getOrder\n";
    let (output, server) = run(tests, "/noreflect").await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let said = said(&output);
    assert!(said.contains("V5136") && said.contains("does not support gRPC reflection"), "{said}");
    assert_eq!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/GetOrder"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_rpc_the_reflected_service_lacks_is_v5135_before_sending() {
    let tests = "tests:\n  - id: listsOrders\n    call: orders#listOrders\n";
    let (output, server) = run(tests, "").await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let said = said(&output);
    assert!(said.contains("V5135") && said.contains("unknown rpc `ListOrders` in `orders.v1.OrderService`"), "{said}");
    assert_eq!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/ListOrders"), 0);
}
