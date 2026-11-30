//! The mock's `orders/v1/orders.proto` as compiled descriptors, built by hand so the executor's
//! tests need no `.proto` compiler: `orders.v1.OrderService/GetOrder(GetOrderRequest) -> Order`.

use prost_reflect::prost::Message;
use prost_reflect::prost_types::field_descriptor_proto::{Label, Type};
use prost_reflect::prost_types::{
    DescriptorProto, EnumDescriptorProto, EnumValueDescriptorProto, FieldDescriptorProto, FileDescriptorProto,
    FileDescriptorSet, MethodDescriptorProto, ServiceDescriptorProto,
};
use vc_model::{GrpcCall, Protocol};

use crate::fixture::Fixture;

/// The `.proto`'s project path, as the compile keys its descriptors.
pub const PROTO: &str = "orders/v1/orders.proto";

/// The encoded `FileDescriptorSet` of the mock's `.proto`.
pub fn descriptors() -> Vec<u8> {
    let request = message("GetOrderRequest", vec![field(("order_id", "orderId"), (1, Type::String), None)]);
    let order = message(
        "Order",
        vec![
            field(("id", "id"), (1, Type::String), None),
            field(("state", "state"), (2, Type::Enum), Some(".orders.v1.State")),
            field(("total_cents", "totalCents"), (3, Type::Int64), None),
        ],
    );
    let states = ["STATE_UNSPECIFIED", "PLACED", "PACKED", "SHIPPED"].into_iter().zip(0..);
    let state = EnumDescriptorProto {
        name: Some("State".to_owned()),
        value: states
            .map(|(name, number)| EnumValueDescriptorProto {
                name: Some(name.to_owned()),
                number: Some(number),
                options: None,
            })
            .collect(),
        ..EnumDescriptorProto::default()
    };
    let rpc = MethodDescriptorProto {
        name: Some("GetOrder".to_owned()),
        input_type: Some(".orders.v1.GetOrderRequest".to_owned()),
        output_type: Some(".orders.v1.Order".to_owned()),
        ..MethodDescriptorProto::default()
    };
    let service = ServiceDescriptorProto { name: Some("OrderService".to_owned()), method: vec![rpc], options: None };
    let file = FileDescriptorProto {
        name: Some(PROTO.to_owned()),
        package: Some("orders.v1".to_owned()),
        message_type: vec![request, order],
        enum_type: vec![state],
        service: vec![service],
        syntax: Some("proto3".to_owned()),
        ..FileDescriptorProto::default()
    };
    FileDescriptorSet { file: vec![file] }.encode_to_vec()
}

/// A `call:` of the `grpc` api `orders.v1.OrderService/<rpc>` whose `.proto` is the mock's, with
/// its descriptors in the program.
pub fn grpc_call(fixture: &mut Fixture, rpc: &str) -> vc_model::ActionId {
    let call = fixture.call(&format!("/orders.v1.OrderService/{rpc}"));
    let api = fixture.api_mut(call);
    api.protocol = Protocol::Grpc;
    api.method = vc_model::Method::Post;
    let service = "orders.v1.OrderService".to_owned();
    api.grpc = Some(GrpcCall { service, rpc: rpc.to_owned(), proto: Some(PROTO.to_owned()), kind: None });
    drop(fixture.program.descriptors.insert(PROTO.to_owned(), descriptors()));
    call
}

fn message(name: &str, field: Vec<FieldDescriptorProto>) -> DescriptorProto {
    DescriptorProto { name: Some(name.to_owned()), field, ..DescriptorProto::default() }
}

fn field((name, json): (&str, &str), (number, kind): (i32, Type), named: Option<&str>) -> FieldDescriptorProto {
    FieldDescriptorProto {
        name: Some(name.to_owned()),
        json_name: Some(json.to_owned()),
        number: Some(number),
        label: Some(Label::Optional.into()),
        r#type: Some(kind.into()),
        type_name: named.map(str::to_owned),
        ..FieldDescriptorProto::default()
    }
}
