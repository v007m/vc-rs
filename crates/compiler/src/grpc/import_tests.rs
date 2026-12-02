use std::collections::BTreeMap;

use prost_reflect::DescriptorPool;

use super::{proto_descriptors, proto_roots};

const ORDERS: &str = "syntax = \"proto3\";\npackage shop.v1;\nimport \"shop/money.proto\";\nimport \"google/protobuf/timestamp.proto\";\nmessage Order { Money total = 1; google.protobuf.Timestamp at = 2; }\nservice Orders { rpc Get(Order) returns (Order); }\n";
const MONEY: &str = "syntax = \"proto3\";\npackage shop.v1;\nmessage Money { int64 cents = 1; }\n";

fn config(yaml: &str) -> vc_parser::Node {
    vc_parser::parse(vc_model::SourceFileId::new(0), vc_parser::Syntax::Yaml, yaml).0.unwrap()
}

fn texts(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect()
}

#[test]
fn the_roots_are_the_configs_or_else_proto() {
    assert_eq!(proto_roots(None), ["proto"]);
    assert_eq!(proto_roots(Some(&config("name: x\n"))), ["proto"]);
    let set = config("grpc:\n  protoRoots: [api/proto, vendor]\n");
    assert_eq!(proto_roots(Some(&set)), ["api/proto", "vendor"]);
}

#[test]
fn a_proto_builds_with_its_imports_under_its_import_name() {
    let files = texts(&[("proto/shop/orders.proto", ORDERS), ("proto/shop/money.proto", MONEY)]);
    let (name, bytes) = proto_descriptors(files, vec!["proto".to_owned()], "proto/shop/orders.proto").unwrap();
    assert_eq!(name, "shop/orders.proto");
    let pool = DescriptorPool::decode(bytes.as_slice()).unwrap();
    assert!(pool.get_service_by_name("shop.v1.Orders").is_some());
    assert!(pool.get_message_by_name("shop.v1.Money").is_some());
    assert!(pool.get_message_by_name("google.protobuf.Timestamp").is_some());
}

#[test]
fn a_proto_under_no_root_names_the_roots() {
    let files = texts(&[("elsewhere/orders.proto", MONEY)]);
    let error = proto_descriptors(files, vec!["proto".to_owned(), "vendor".to_owned()], "elsewhere/orders.proto");
    assert_eq!(error, Err("it is under no proto root; `grpc.protoRoots` is proto, vendor".to_owned()));
}

#[test]
fn a_proto_that_does_not_build_says_why() {
    let files = texts(&[("proto/shop/orders.proto", ORDERS)]);
    let error = proto_descriptors(files, vec!["proto".to_owned()], "proto/shop/orders.proto").unwrap_err();
    assert!(error.contains("shop/money.proto"), "{error}");
}
