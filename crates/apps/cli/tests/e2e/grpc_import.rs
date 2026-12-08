//! `vc import grpc` (#94 stage 7, D840–D843): the mock's `.proto` in the project, or the mock
//! asked through reflection, becomes an api file `vc check` passes and a test can call.

use std::fs;

use vc_mock_server::MockServer;

use crate::{Project, STREAM_CONFIG, said};

/// The mock's own `.proto`, under the project's default `proto` root.
const PROTO: (&str, &str) =
    ("proto/orders/v1/orders.proto", include_str!("../../../../../bench/mock/proto/orders/v1/orders.proto"));

/// A test of the imported `order#getOrder`, its body naming a placed order.
const READS: (&str, &str) = (
    "services/order/reads.test.yaml",
    concat!(
        "tests:\n  - id: readsAShippedOrder\n    call: order#getOrder\n    body: {orderId: o-1}\n",
        "    expect:\n      body: {match: {id: o-1, state: SHIPPED}}\n",
    ),
);

#[test]
fn a_proto_in_the_project_imports_to_an_api_file_that_checks_clean() {
    let project = Project::new(&[STREAM_CONFIG, PROTO]);
    let output = project.vc(&["import", "grpc", "proto/orders/v1/orders.proto"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let api = fs::read_to_string(project.path().join("services/order/order.api.yaml")).unwrap();
    assert!(api.contains("grpc:\n  service: orders.v1.OrderService\n  proto: orders/v1/orders.proto\n"), "{api}");
    let check = project.vc(&["check"]).output().unwrap();
    assert_eq!(check.status.code(), Some(0), "{}", said(&check));
    assert!(said(&check).contains("0 errors · 0 warnings"), "{}", said(&check));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_reflection_imports_to_an_api_file_a_test_runs_against() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[STREAM_CONFIG, READS]);
    let url = server.base_url().replacen("http", "grpc", 1);
    let output = project.vc(&["import", "grpc", &url]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let api = fs::read_to_string(project.path().join("services/order/order.api.yaml")).unwrap();
    assert!(api.contains("  service: orders.v1.OrderService\n  reflection: true\n"), "{api}");
    let config = fs::read_to_string(project.path().join("vibranium.config.yaml")).unwrap();
    assert!(config.contains(&format!("orderUrl: {url}")), "{config}");
    let run = project.vc(&["run"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_without_reflection_is_refused_with_v5136_and_writes_nothing() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[STREAM_CONFIG]);
    let url = format!("{}/noreflect", server.base_url().replacen("http", "grpc", 1));
    let output = project.vc(&["import", "grpc", &url]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("V5136"), "{}", said(&output));
    assert!(!project.path().join("services").exists());
}
