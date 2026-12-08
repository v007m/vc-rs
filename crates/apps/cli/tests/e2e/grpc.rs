//! `grpc` apis against the mock's `orders.v1.OrderService` over the real HTTP/2 transport (#94
//! stage 4, D824, D825): the JSON body encoded by the rpc's descriptors, the reply decoded back,
//! `expect.status` and `saveOn` read as gRPC codes, and the status message and trailers; and its
//! streaming rpcs (stage 5, D829–D835): a server stream, a client stream and a bidirectional one.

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
        "  - id: getOrder\n    grpc: {rpc: GetOrder}\n    timeout: 5s\n    vars: {orderId: o-1}\n",
        "    body: {orderId: '${var.orderId}'}\n",
        "  - id: findOrder\n    grpc: {rpc: GetOrder}\n    timeout: 5s\n    vars: {orderId: o-1}\n",
        "    body: {orderId: '${var.orderId}'}\n    save: {orderState: '${response.body.state}'}\n",
        "  - id: watchOrder\n    grpc: {rpc: WatchOrder}\n    timeout: 5s\n    vars: {orderId: o-1}\n",
        "    body: {orderId: '${var.orderId}'}\n    exchange:\n      - receive: {data: {match: {state: SHIPPED}}}\n",
        "  - id: placeOrders\n    grpc: {rpc: PlaceOrders}\n    timeout: 5s\n",
        "    exchange:\n      - send: {id: a, totalCents: '1'}\n      - receive: {data: {match: {count: 1}}}\n",
        "  - id: trackOrders\n    grpc: {rpc: TrackOrders}\n    timeout: 5s\n",
        "    exchange:\n      - send: {orderId: o-1}\n      - receive: {data: {match: {id: o-1}}}\n",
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

/// `tests` with one `readsAMissingOrder` step on `api` whose `expect` is `expect`, run over `scheme`.
async fn missing(api: &str, expect: &str, scheme: &str) -> Output {
    let exchange = if api == "watchOrder" { "    exchange: []\n" } else { "" };
    let tests = format!(
        "tests:\n  - id: readsAMissingOrder\n    call: orders#{api}\n    vars: {{orderId: o-9}}\n{exchange}    expect:\n      status: NOT_FOUND\n{expect}"
    );
    run(&tests, scheme, &[]).await.0
}

#[tokio::test(flavor = "multi_thread")]
async fn expect_status_message_and_trailers_are_checked_on_a_unary_rpc_and_a_wrong_value_fails() {
    let right = "      statusMessage: {$contains: not found}\n      trailers: {X-Request-Id: {$exists: true}}\n";
    let output = missing("getOrder", right, "grpc").await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let wrong = missing("getOrder", "      statusMessage: {$contains: no such order}\n", "grpc").await;
    assert_eq!(wrong.status.code(), Some(1), "a status message that does not match fails: {}", said(&wrong));
    assert!(
        said(&wrong).contains("expect.statusMessage") && said(&wrong).contains("order o-9 not found"),
        "{}",
        said(&wrong)
    );
    let wrong = missing("getOrder", "      trailers: {x-request-id: nope}\n", "grpc").await;
    assert_eq!(wrong.status.code(), Some(1), "a trailer with another value fails: {}", said(&wrong));
    assert!(said(&wrong).contains("expect.trailers"), "{}", said(&wrong));
    let absent = missing("getOrder", "      trailers: {x-missing: {$exists: true}}\n", "grpc").await;
    assert_eq!(absent.status.code(), Some(1), "a trailer that is not there fails: {}", said(&absent));
}

#[tokio::test(flavor = "multi_thread")]
async fn expect_status_message_and_trailers_are_checked_on_a_streaming_rpc_and_a_wrong_value_fails() {
    let right = "      statusMessage: {$contains: not found}\n";
    let output = missing("watchOrder", right, "http").await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let wrong = missing("watchOrder", "      statusMessage: {$contains: no such order}\n", "http").await;
    assert_eq!(wrong.status.code(), Some(1), "{}", said(&wrong));
    assert!(said(&wrong).contains("expect.statusMessage"), "{}", said(&wrong));
    let wrong = missing("watchOrder", "      trailers: {x-request-id: nope}\n", "http").await;
    assert_eq!(wrong.status.code(), Some(1), "{}", said(&wrong));
    assert!(said(&wrong).contains("expect.trailers"), "{}", said(&wrong));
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

#[tokio::test(flavor = "multi_thread")]
async fn a_server_stream_reads_each_message_to_its_trailers() {
    let tests = concat!(
        "tests:\n  - id: watchesAnOrderShip\n    call: orders#watchOrder\n    exchange:\n",
        "      - receive: {data: {match: {state: PACKED}}}\n",
        "    expect:\n      status: OK\n      cel:\n        all three: 'size(response.messages) == 3'\n",
        "        last: \"response.messages[2].data.state == 'SHIPPED'\"\n",
        "  - id: watchesAMissingOrder\n    call: orders#watchOrder\n    vars: {orderId: o-9}\n",
        "    exchange: []\n    expect:\n      status: NOT_FOUND\n      cel:\n        none: 'size(response.messages) == 0'\n",
    );
    let (output, server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/WatchOrder"), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_stream_sends_each_message_and_reads_the_one_reply() {
    let tests = concat!(
        "tests:\n  - id: placesTwoOrders\n    call: orders#placeOrders\n    exchange:\n",
        "      - send: {id: a, totalCents: '100'}\n      - send: {id: b, totalCents: '250'}\n",
        "      - receive: {data: {match: {count: 2, totalCents: '350'}}}\n",
        "    expect:\n      status: OK\n",
    );
    let (output, _server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bidirectional_stream_answers_each_send_as_it_arrives() {
    let tests = concat!(
        "tests:\n  - id: tracksTwoOrders\n    call: orders#trackOrders\n    exchange:\n",
        "      - send: {orderId: o-1}\n      - receive: {data: {match: {id: o-1, state: SHIPPED}}}\n",
        "      - send: {orderId: o-2}\n      - receive: {data: {match: {id: o-2, state: PACKED}}}\n",
        "    expect:\n      status: OK\n      cel:\n        two: 'size(response.messages) == 2'\n",
    );
    let (output, _server) = run(tests, "grpc", &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_on_an_rpc_whose_client_does_not_stream_fails_the_call() {
    let tests = concat!(
        "tests:\n  - id: sendsToAServerStream\n    call: orders#watchOrder\n    exchange:\n",
        "      - send: {orderId: o-2}\n",
    );
    let (output, _server) = run(tests, "http", &[]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(said(&output).contains("only reads"), "{}", said(&output));
}

/// `vc load` with a unary gRPC call in its mix (#94 stage 7): every iteration is a `GetOrder`
/// on the shared HTTP/2 connection, none fails, and the thresholds hold.
#[tokio::test(flavor = "multi_thread")]
async fn a_load_scenario_mixes_a_unary_grpc_call_and_its_thresholds_hold() {
    let server = MockServer::start().await.unwrap();
    let tests = "tests:\n  - id: readsAShippedOrder\n    call: orders#getOrder\n    expect: {status: OK, body: {match: {state: SHIPPED}}}\n";
    let scenario = concat!(
        "name: Reading orders\nmix:\n  - test: orders.reads#readsAShippedOrder\n    weight: 1\n",
        "stages:\n  - {duration: 2s, users: 2}\nthresholds: {errorRate: {$lt: 1%}, p90: {$lt: 5s}}\n",
    );
    let files = [
        STREAM_CONFIG,
        PROTO,
        ORDERS,
        ("services/orders/reads.test.yaml", tests),
        ("load/orders/peak.load.yaml", scenario),
    ];
    let project = Project::new(&files);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "orders.peak", "--set", &base, "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["breaches"].as_array().is_some_and(Vec::is_empty), "{report:#}");
    assert!(server.stats().await.unwrap().count("POST /orders.v1.OrderService/GetOrder") > 2, "{report:#}");
}
