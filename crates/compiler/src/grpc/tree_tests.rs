use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Broken, Tree};

const ORDERS: &str = r#"syntax = "proto3";
package shop.v1;
import "google/protobuf/timestamp.proto";
import "shop/v1/money.proto";
service Orders {
  rpc GetOrder (GetOrderRequest) returns (Order);
  rpc Watch (GetOrderRequest) returns (stream Order);
}
message GetOrderRequest { string order_id = 1; }
message Order { string id = 1; Money total = 2; google.protobuf.Timestamp placed_at = 3; }
"#;

const MONEY: &str = "syntax = \"proto3\";\npackage shop.v1;\nmessage Money { int64 cents = 1; string currency = 2; }\n";

fn tree(files: &[(&str, &str)], roots: &[&str]) -> Arc<Tree> {
    let texts: BTreeMap<String, String> =
        files.iter().map(|(path, text)| ((*path).to_owned(), (*text).to_owned())).collect();
    Arc::new(Tree::new(texts, roots.iter().map(|root| (*root).to_owned()).collect()))
}

#[test]
fn an_import_name_is_found_under_the_first_root_that_has_it() {
    let tree = tree(&[("proto/a.proto", ""), ("vendor/a.proto", ""), ("vendor/b.proto", "")], &["proto", "vendor/"]);
    assert_eq!(tree.path("a.proto"), Some("proto/a.proto"));
    assert_eq!(tree.path("b.proto"), Some("vendor/b.proto"));
    assert_eq!(tree.path("c.proto"), None);
    let root = self::tree(&[("a.proto", "")], &["."]);
    assert_eq!(root.path("a.proto"), Some("a.proto"));
}

#[test]
fn a_file_builds_with_its_siblings_and_the_well_known_types() {
    let tree = tree(&[("proto/shop/v1/orders.proto", ORDERS), ("proto/shop/v1/money.proto", MONEY)], &["proto"]);
    let pool = tree.build("shop/v1/orders.proto").unwrap();
    let service = pool.get_service_by_name("shop.v1.Orders").unwrap();
    let watch = service.methods().find(|method| method.name() == "Watch").unwrap();
    assert!(watch.is_server_streaming() && !watch.is_client_streaming());
    assert!(pool.get_message_by_name("google.protobuf.Timestamp").is_some());
    assert!(pool.get_message_by_name("shop.v1.Money").is_some());
}

#[test]
fn a_file_that_does_not_parse_points_at_its_own_text() {
    let broken = "syntax = \"proto3\";\nmessage Order { string id = }\n";
    let tree = tree(&[("proto/order.proto", broken)], &["proto"]);
    let Err(Broken { message, at: Some((path, range)) }) = tree.build("order.proto") else { panic!("a broken file") };
    assert_eq!(path, "proto/order.proto");
    assert_eq!(broken.get(range).map(str::trim), Some("}"), "{message}");
}

#[test]
fn an_unknown_type_points_at_the_file_that_names_it() {
    let tree = tree(
        &[("proto/shop/v1/orders.proto", ORDERS), ("proto/shop/v1/money.proto", "syntax = \"proto3\";\n")],
        &["proto"],
    );
    let Err(Broken { message, at: Some((path, range)) }) = tree.build("shop/v1/orders.proto") else { panic!("broken") };
    assert_eq!(path, "proto/shop/v1/orders.proto");
    assert_eq!(ORDERS.get(range), Some("Money"), "{message}");
}

#[test]
fn a_missing_import_is_named_in_the_file_that_imports_it() {
    let tree = tree(&[("proto/shop/v1/orders.proto", ORDERS)], &["proto"]);
    let Err(Broken { message, at }) = tree.build("shop/v1/orders.proto") else { panic!("broken") };
    assert!(message.contains("shop/v1/money.proto"), "{message}");
    assert_eq!(at.map(|(path, _)| path), Some("proto/shop/v1/orders.proto".to_owned()));
}

#[test]
fn nothing_outside_the_given_texts_is_read() {
    let tree = tree(&[], &["/etc", "."]);
    let Err(Broken { at, .. }) = tree.build("passwd") else { panic!("no file") };
    assert_eq!(at, None);
}
