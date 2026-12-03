use std::collections::BTreeSet;

use vc_diagnostics::Code;
use vc_model::{ContentHash, Method, Part, RpcKind, SourceFile, SourcePath};

use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

pub const ORDERS: &str = r#"syntax = "proto3";
package shop.v1;
import "google/protobuf/timestamp.proto";
import "common/money.proto";
service Orders {
  rpc GetOrder (GetOrderRequest) returns (Order);
  rpc Watch (GetOrderRequest) returns (stream Order);
  rpc PlaceOrder (PlaceOrderRequest) returns (Order);
}
enum Status { STATUS_UNSPECIFIED = 0; PLACED = 1; SHIPPED = 2; }
message GetOrderRequest { string order_id = 1; }
message PlaceOrderRequest {
  string customer_id = 1;
  Money total = 2;
  repeated string tags = 3;
  map<string, int32> quantities = 4;
  Status status = 5;
  bool gift = 6;
  double weight = 7;
  google.protobuf.Timestamp deliver_by = 8;
}
message Order { string id = 1; Money total = 2; Status status = 3; }
"#;

pub const MONEY: &str =
    "syntax = \"proto3\";\npackage shop.v1;\nmessage Money { int64 cents = 1; string currency = 2; }\n";

pub fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// The orders api file: its `grpc` block is `block`, its apis `apis`.
pub fn api_file(block: &str, apis: &str) -> String {
    format!("type: grpc\nbaseUrl: ${{var.baseUrl}}\n{block}apis:\n{apis}")
}

const BLOCK: &str = "grpc:\n  service: shop.v1.Orders\n  proto: shop/v1/orders.proto\n";

/// A project of `api` and the `.proto` files `protos`, all of them listed as assets.
pub fn compile(api: &str, protos: &[(&str, &str)]) -> Compiled {
    let mut files = vec![file("vibranium.config.yaml", CONFIG), file("services/orders/orders.api.yaml", api)];
    files.extend(protos.iter().map(|(path, text)| file(path, text)));
    let assets: BTreeSet<SourcePath> = protos.iter().map(|(path, _)| SourcePath::new(path).unwrap()).collect();
    crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() })
}

fn shop(api: &str) -> Compiled {
    compile(api, &[("proto/shop/v1/orders.proto", ORDERS), ("proto/common/money.proto", MONEY)])
}

pub fn codes(compiled: &Compiled) -> Vec<(Code, String)> {
    compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect()
}

#[test]
fn a_grpc_api_posts_to_its_rpc_with_the_descriptors_of_its_proto() {
    let compiled = shop(&api_file(BLOCK, "  - id: getOrder\n    grpc: {rpc: GetOrder}\n    body: {orderId: o-1}\n"));
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let api = program.apis.values().next().unwrap();
    assert_eq!(api.method, Method::Post);
    assert_eq!(api.path.parts, vec![Part::Literal("/shop.v1.Orders/GetOrder".to_owned())]);
    let call = api.grpc.as_ref().unwrap();
    assert_eq!((call.service.as_str(), call.rpc.as_str()), ("shop.v1.Orders", "GetOrder"));
    assert_eq!((call.proto.as_deref(), call.kind), (Some("proto/shop/v1/orders.proto"), Some(RpcKind::Unary)));
    let keys: Vec<&str> = program.descriptors.keys().map(String::as_str).collect();
    assert_eq!(keys, ["proto/shop/v1/orders.proto"]);
    let pool = prost_reflect::DescriptorPool::decode(program.descriptors[keys[0]].as_slice()).unwrap();
    assert!(pool.get_message_by_name("shop.v1.Money").is_some(), "the imports travel with it");
}

#[test]
fn the_proto_files_under_the_roots_are_wanted_once_an_api_file_names_one() {
    let api = api_file(BLOCK, "  - id: getOrder\n    grpc: {rpc: GetOrder}\n");
    let files = [file("vibranium.config.yaml", CONFIG), file("services/orders/orders.api.yaml", &api)];
    let listed = ["proto/shop/v1/orders.proto", "proto/common/money.proto", "elsewhere/x.proto", "proto/notes.txt"];
    let assets: BTreeSet<SourcePath> = listed.iter().map(|path| SourcePath::new(path).unwrap()).collect();
    let input = CompileInput { files: files.to_vec(), assets: Some(assets.clone()), ..CompileInput::default() };
    let wanted: Vec<String> = crate::compile(input).data_wanted.iter().map(|w| w.path.as_str().to_owned()).collect();
    assert_eq!(wanted, ["proto/common/money.proto", "proto/shop/v1/orders.proto"]);
    let plain = file("services/orders/orders.api.yaml", "baseUrl: x\napis:\n  - id: a\n    path: /a\n");
    let input = CompileInput { files: vec![files[0].clone(), plain], assets: Some(assets), ..CompileInput::default() };
    assert!(crate::compile(input).data_wanted.is_empty(), "no api file names a `.proto`");
}

#[test]
fn a_proto_not_given_yet_is_not_checked() {
    let api = api_file(BLOCK, "  - id: getOrder\n    grpc: {rpc: Nope}\n");
    let files = vec![file("vibranium.config.yaml", CONFIG), file("services/orders/orders.api.yaml", &api)];
    let assets = Some(BTreeSet::from([SourcePath::new("proto/shop/v1/orders.proto").unwrap()]));
    let compiled = crate::compile(CompileInput { files, assets, ..CompileInput::default() });
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let call = program.apis.values().next().unwrap().grpc.clone().unwrap();
    assert_eq!((call.proto, call.kind), (None, None));
}

#[test]
fn a_file_of_grpc_apis_without_a_grpc_block_is_v1005() {
    let compiled = shop(&api_file("", "  - id: getOrder\n    grpc: {rpc: GetOrder}\n"));
    let found = codes(&compiled);
    assert!(found.iter().any(|(code, message)| *code == Code::V1005 && message.contains("`grpc`")), "{found:?}");
}

#[test]
fn a_proto_under_no_root_is_v2004_with_the_close_name() {
    let block = "grpc:\n  service: shop.v1.Orders\n  proto: shop/v1/order.proto\n";
    let compiled = shop(&api_file(block, "  - id: getOrder\n    grpc: {rpc: GetOrder}\n"));
    let found: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2004).collect();
    let [absent] = found.as_slice() else { panic!("{:?}", compiled.diagnostics) };
    assert_eq!(absent.message, "`grpc.proto` names shop/v1/order.proto, which is under no `grpc.protoRoots` folder");
    assert_eq!(absent.fixes[0].title, "Replace with shop/v1/orders.proto");
}

#[test]
fn the_config_moves_the_roots() {
    let config = format!("{CONFIG}grpc:\n  protoRoots: [api/protos, vendor]\n");
    let api = api_file(BLOCK, "  - id: getOrder\n    grpc: {rpc: GetOrder}\n");
    let protos = [("api/protos/shop/v1/orders.proto", ORDERS), ("vendor/common/money.proto", MONEY)];
    let mut files = vec![file("vibranium.config.yaml", &config), file("services/orders/orders.api.yaml", &api)];
    files.extend(protos.iter().map(|(path, text)| file(path, text)));
    let assets = protos.iter().map(|(path, _)| SourcePath::new(path).unwrap()).collect();
    let compiled = crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() });
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let call = program.apis.values().next().unwrap().grpc.clone().unwrap();
    assert_eq!(call.proto.as_deref(), Some("api/protos/shop/v1/orders.proto"));
}

#[test]
fn a_proto_that_does_not_build_is_v1018_in_the_proto_once() {
    let broken = ORDERS.replace("Money total = 2; Status", "Mony total = 2; Status");
    let apis = "  - id: getOrder\n    grpc: {rpc: GetOrder}\n  - id: watch\n    grpc: {rpc: Watch}\n";
    let compiled = compile(
        &api_file(BLOCK, apis),
        &[("proto/shop/v1/orders.proto", &broken), ("proto/common/money.proto", MONEY)],
    );
    let found: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V1018).collect();
    let [unbuilt] = found.as_slice() else { panic!("{:?}", compiled.diagnostics) };
    assert!(unbuilt.message.starts_with("shop/v1/orders.proto does not compile: "), "{}", unbuilt.message);
    let span = unbuilt.primary.span;
    let file = compiled.files.get(span.file).unwrap();
    assert_eq!(file.path.as_str(), "proto/shop/v1/orders.proto");
    assert_eq!(&file.text[span.start.offset..span.end.offset], "Mony");
    assert_eq!(unbuilt.secondary.len(), 1, "the api file's `proto:` is named too");
    assert!(compiled.program.is_none());
}

#[test]
fn an_unknown_service_or_rpc_is_v2319_with_the_close_name() {
    let block = "grpc:\n  service: shop.v1.Order\n  proto: shop/v1/orders.proto\n";
    let found = codes(&shop(&api_file(block, "  - id: getOrder\n    grpc: {rpc: GetOrder}\n")));
    assert_eq!(found, [(Code::V2319, "the `.proto` declares no service `shop.v1.Order`".to_owned())]);
    let compiled = shop(&api_file(BLOCK, "  - id: getOrder\n    grpc: {rpc: GetOrdr}\n"));
    let [unknown] = compiled.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", compiled.diagnostics) };
    assert_eq!((unknown.code, unknown.message.as_str()), (Code::V2319, "the `.proto` declares no rpc `GetOrdr`"));
    assert_eq!(unknown.fixes[0].title, "Replace with GetOrder");
}

#[test]
fn a_streaming_rpc_needs_an_exchange_and_a_unary_one_refuses_it() {
    let found = codes(&shop(&api_file(BLOCK, "  - id: watch\n    grpc: {rpc: Watch}\n")));
    assert_eq!(found, [(Code::V2321, "`Watch` streams, so the api needs an `exchange`".to_owned())]);
    let unary = "  - id: getOrder\n    grpc: {rpc: GetOrder}\n    exchange:\n      - receive: {id: o-1}\n";
    let found = codes(&shop(&api_file(BLOCK, unary)));
    assert!(
        found.contains(&(Code::V2321, "`GetOrder` is unary, so the api takes no `exchange`".to_owned())),
        "{found:?}"
    );
    let streaming =
        "  - id: watch\n    grpc: {rpc: Watch}\n    exchange:\n      - receive: {data: {match: {id: o-1}}}\n";
    let compiled = shop(&api_file(BLOCK, streaming));
    assert!(!codes(&compiled).iter().any(|(code, _)| *code == Code::V2321), "{:?}", compiled.diagnostics);
    assert!(compiled.program.is_some(), "{:?}", compiled.diagnostics);
    let kind = compiled.program.as_ref().and_then(|program| program.apis.values().next()?.grpc.as_ref()?.kind);
    assert_eq!(kind, Some(RpcKind::ServerStream));
}

#[test]
fn a_send_on_an_rpc_whose_client_does_not_stream_is_v2213_and_a_message_has_data_or_error() {
    let api = "  - id: watch\n    grpc: {rpc: Watch}\n    exchange:\n      - send: {orderId: o-1}\n      - receive: {dta: {id: o-1}}\n";
    let found = codes(&shop(&api_file(BLOCK, api)));
    let refused = (Code::V2213, "`send` does not apply to `Watch`, which takes one request".to_owned());
    let stray = (Code::V1004, "a `grpc` message has no field `dta`".to_owned());
    assert_eq!(found, [stray, refused]);
}

#[test]
fn reflection_leaves_the_rpc_to_the_run() {
    let block = "grpc:\n  service: shop.v1.Orders\n  reflection: true\n";
    let compiled = compile(&api_file(block, "  - id: getOrder\n    grpc: {rpc: Anything}\n"), &[]);
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let call = program.apis.values().next().unwrap().grpc.clone().unwrap();
    assert_eq!((call.rpc.as_str(), call.proto, call.kind), ("Anything", None, None));
    assert!(program.descriptors.is_empty());
}

#[test]
fn the_old_rpc_key_is_v1019_and_a_grpc_block_without_an_rpc_is_v1005() {
    let old = shop(&api_file(BLOCK, "  - id: getOrder\n    rpc: GetOrder\n"));
    assert_eq!(codes(&old).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V1019]);
    let bare = shop(&api_file(BLOCK, "  - id: getOrder\n    grpc: {}\n"));
    assert_eq!(codes(&bare).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V1005]);
}

#[test]
fn an_api_level_grpc_block_on_another_type_is_v2213() {
    for kind in ["", "type: graphql\n", "type: sse\n", "type: websocket\n"] {
        let apis = "apis:\n  - id: getOrder\n    path: /o\n    grpc: {rpc: GetOrder}\n";
        let compiled = compile(&format!("{kind}baseUrl: ${{var.baseUrl}}\n{apis}"), &[]);
        let strays: Vec<_> = codes(&compiled).into_iter().filter(|(code, _)| *code == Code::V2213).collect();
        assert_eq!(strays.len(), 1, "{kind}: {:?}", codes(&compiled));
        assert!(strays[0].1.contains("`grpc` does not apply to"), "{strays:?}");
    }
}
