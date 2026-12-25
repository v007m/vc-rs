use vc_model::{GrpcCall, Program};

use super::Descriptors;
use crate::grpc_fixture::{PROTO, descriptors};

fn program(bytes: Vec<u8>) -> Program {
    let mut program = Program::default();
    drop(program.descriptors.insert(PROTO.to_owned(), bytes));
    program
}

fn call(service: &str, rpc: &str, proto: Option<&str>) -> GrpcCall {
    GrpcCall { service: service.to_owned(), rpc: rpc.to_owned(), proto: proto.map(str::to_owned), kind: None }
}

#[test]
fn a_method_is_found_by_its_proto_service_and_rpc() {
    let found =
        Descriptors::decode(&program(descriptors())).method(&call("orders.v1.OrderService", "GetOrder", Some(PROTO)));
    let method = found.unwrap();
    assert_eq!(
        (method.input().full_name(), method.output().full_name()),
        ("orders.v1.GetOrderRequest", "orders.v1.Order")
    );
}

#[test]
fn a_method_that_cannot_be_found_says_why() {
    let decoded = Descriptors::decode(&program(descriptors()));
    let cases = [
        (call("orders.v1.OrderService", "GetOrder", None), "the server has not reflected orders.v1.OrderService"),
        (
            call("orders.v1.OrderService", "GetOrder", Some("other.proto")),
            "no descriptors were compiled for other.proto",
        ),
        (
            call("orders.v1.Missing", "GetOrder", Some(PROTO)),
            "unknown service `orders.v1.Missing` in orders/v1/orders.proto",
        ),
        (
            call("orders.v1.OrderService", "ListOrders", Some(PROTO)),
            "unknown rpc `ListOrders` in `orders.v1.OrderService`",
        ),
    ];
    for (named, why) in cases {
        assert_eq!(decoded.method(&named).map(|method| method.full_name().to_owned()), Err(why.to_owned()));
    }
}

#[test]
fn descriptors_that_do_not_decode_are_reported_when_used() {
    let decoded = Descriptors::decode(&program(vec![0xFF, 0xFF]));
    let why = decoded.method(&call("orders.v1.OrderService", "GetOrder", Some(PROTO))).unwrap_err();
    assert!(why.starts_with("the descriptors of orders/v1/orders.proto do not load: "), "{why}");
    assert_eq!(format!("{decoded:?}"), r#"{"orders/v1/orders.proto"}"#);
}

#[tokio::test]
async fn each_reflected_service_has_one_slot_that_its_rpcs_are_found_in_once_filled() {
    let mut fixture = crate::fixture::Fixture::new();
    for rpc in ["GetOrder", "WatchOrder"] {
        let id = crate::grpc_fixture::grpc_call(&mut fixture, rpc);
        fixture.api_mut(id).grpc.as_mut().unwrap().proto = None;
    }
    let decoded = Descriptors::decode(&fixture.program);
    assert_eq!(format!("{decoded:?}"), r#"{"orders/v1/orders.proto", "orders.v1.OrderService"}"#);
    assert!(decoded.slot("orders.v1.Missing").is_none(), "only reflected services have a slot");
    let pool = prost_reflect::DescriptorPool::decode(descriptors().as_slice()).unwrap();
    decoded.slot("orders.v1.OrderService").unwrap().set(pool).unwrap();
    let found = decoded.method(&call("orders.v1.OrderService", "WatchOrder", None)).unwrap();
    assert_eq!(found.full_name(), "orders.v1.OrderService.WatchOrder");
}
