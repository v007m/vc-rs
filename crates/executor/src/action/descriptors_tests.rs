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
        (
            call("orders.v1.OrderService", "GetOrder", None),
            "/orders.v1.OrderService/GetOrder reads its descriptors by reflection, which vc does not do yet",
        ),
        (
            call("orders.v1.OrderService", "GetOrder", Some("other.proto")),
            "no descriptors were compiled for other.proto",
        ),
        (call("orders.v1.Missing", "GetOrder", Some(PROTO)), "orders/v1/orders.proto has no service orders.v1.Missing"),
        (call("orders.v1.OrderService", "ListOrders", Some(PROTO)), "orders.v1.OrderService has no rpc ListOrders"),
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
