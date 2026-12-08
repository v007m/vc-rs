use prost_reflect::DescriptorPool;
use serde_json::json;

use super::skeleton;
use crate::grpc::fixture::{ORDERS, compiled};

const SHAPES: &str = r#"
syntax = "proto3";
package shapes.v1;

import "google/protobuf/timestamp.proto";

enum Colour { COLOUR_UNSPECIFIED = 0; RED = 1; }

message Leaf { string label = 1; }

message Tree {
  string name = 1;
  repeated Tree children = 2;
  Tree parent = 3;
}

message Everything {
  string text = 1;
  bytes blob = 2;
  bool on = 3;
  int32 small = 4;
  int64 big = 5;
  uint64 unsigned_big = 6;
  sint64 signed_big = 7;
  fixed64 fixed_big = 8;
  sfixed64 sfixed_big = 9;
  double ratio = 10;
  float share = 11;
  uint32 count = 12;
  Colour colour = 13;
  repeated string tags = 14;
  map<string, int32> scores = 15;
  Leaf leaf = 16;
  repeated Leaf leaves = 17;
  optional string nickname = 18;
  oneof contact { string email = 19; string phone = 20; }
  google.protobuf.Timestamp created_at = 21;
  Tree tree = 22;
}
"#;

fn message(name: &str) -> prost_reflect::MessageDescriptor {
    let bytes = compiled(&[("shapes.proto", SHAPES), ("orders.proto", ORDERS)], "shapes.proto");
    let pool = DescriptorPool::decode(bytes.as_slice()).unwrap();
    pool.get_message_by_name(name).unwrap()
}

#[test]
fn every_field_is_at_its_zero_value_under_its_json_name() {
    let body = skeleton(&message("shapes.v1.Everything"));
    assert_eq!(
        body,
        json!({
            "text": "",
            "blob": "",
            "on": false,
            "small": 0,
            "big": "0",
            "unsignedBig": "0",
            "signedBig": "0",
            "fixedBig": "0",
            "sfixedBig": "0",
            "ratio": 0,
            "share": 0,
            "count": 0,
            "colour": "COLOUR_UNSPECIFIED",
            "tags": [],
            "scores": {},
            "leaf": { "label": "" },
            "leaves": [],
            "nickname": "",
            "tree": { "name": "", "children": [], "parent": {} }
        })
    );
}

#[test]
fn a_real_oneof_and_a_well_known_type_are_left_for_the_author() {
    let body = skeleton(&message("shapes.v1.Everything"));
    for left in ["email", "phone", "createdAt"] {
        assert!(body.get(left).is_none(), "{left} is not drafted: {body}");
    }
    assert_eq!(body.get("nickname"), Some(&json!("")), "a proto3 `optional` is drafted");
}

#[test]
fn a_recursive_message_stops_at_the_type_already_open() {
    let body = skeleton(&message("shapes.v1.Tree"));
    assert_eq!(body, json!({ "name": "", "children": [], "parent": {} }));
}

#[test]
fn a_message_with_no_fields_is_an_empty_object() {
    let bytes = compiled(&[("empty.proto", "syntax = \"proto3\"; package e; message Nothing {}")], "empty.proto");
    let pool = DescriptorPool::decode(bytes.as_slice()).unwrap();
    assert_eq!(skeleton(&pool.get_message_by_name("e.Nothing").unwrap()), json!({}));
}

#[test]
fn a_request_from_the_orders_service_names_its_one_field() {
    let bytes = compiled(&[("orders.proto", ORDERS)], "orders.proto");
    let pool = DescriptorPool::decode(bytes.as_slice()).unwrap();
    let request = pool.get_message_by_name("orders.v1.GetOrderRequest").unwrap();
    assert_eq!(skeleton(&request), json!({ "orderId": "" }));
}
