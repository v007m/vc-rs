use std::sync::Arc;

use http::{HeaderMap, HeaderValue};
use vc_interfaces::SourceProvider;
use vc_model::HttpResponse;
use vc_testkit::{FakeTransport, FakeVcs, MemorySources, status};

use crate::sample::builder;
use crate::{Changes, Engine, EngineError, ImportRequest};

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";
const PROTO: &str = include_str!("../../../bench/mock/proto/orders/v1/orders.proto");
const AT: &str = "proto/orders/v1/orders.proto";

/// What `vc import grpc proto/orders/v1/orders.proto` writes to `services/order/order.api.yaml`.
const WRITTEN: &str = r#"name: orders.v1.OrderService
type: grpc
baseUrl: ${var.orderUrl}
grpc:
  service: orders.v1.OrderService
  proto: orders/v1/orders.proto

apis:
  - id: getOrder
    name: Get order
    grpc:
      rpc: GetOrder
    body:
      orderId: ""
  - id: watchOrder
    name: Watch order
    grpc:
      rpc: WatchOrder
    body:
      orderId: ""
    exchange:
      - receive:
          data:
            match: {}
  - id: placeOrders
    name: Place orders
    grpc:
      rpc: PlaceOrders
    exchange:
      - send:
          id: ""
          state: STATE_UNSPECIFIED
          totalCents: "0"
      - receive:
          data:
            match: {}
  - id: trackOrders
    name: Track orders
    grpc:
      rpc: TrackOrders
    exchange:
      - send:
          orderId: ""
      - receive:
          data:
            match: {}
"#;

fn engine(files: &[(&str, &str)], answers: Vec<HttpResponse>) -> Engine {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let sources: Arc<dyn SourceProvider> = Arc::new(MemorySources::new(&files));
    let transport = FakeTransport::scripted(answers.into_iter().map(Ok).collect());
    builder(FakeVcs::default()).sources(sources).transport(Arc::new(transport)).build().unwrap()
}

fn request(source: &str) -> ImportRequest {
    ImportRequest { kind: "grpc".to_owned(), source: source.to_owned(), ..ImportRequest::default() }
}

fn file<'c>(changes: &'c Changes, path: &str) -> &'c str {
    changes.files.iter().find(|file| file.path == path).map_or("", |file| file.after.as_str())
}

fn refusal(result: Result<Changes, EngineError>) -> (String, String) {
    match result {
        Err(EngineError::Edit { reason, help }) => (reason, help.unwrap_or_default()),
        other => panic!("expected a refusal: {other:?}"),
    }
}

#[tokio::test]
async fn a_proto_becomes_an_api_file_of_its_rpcs_that_passes_the_compile_guard() {
    let changes = engine(&[("vibranium.config.yaml", CONFIG), (AT, PROTO)], vec![]).import(&request(AT)).await.unwrap();
    let paths: Vec<&str> = changes.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["services/order/order.api.yaml", "vibranium.config.yaml"]);
    let api = file(&changes, "services/order/order.api.yaml");
    assert!(api.ends_with(WRITTEN), "{api}");
    let files = ["vibranium.config.yaml", "services/order/order.api.yaml"].map(|path| {
        let text = file(&changes, path);
        vc_model::SourceFile {
            path: vc_model::SourcePath::new(path).unwrap(),
            text: text.to_owned(),
            hash: vc_model::ContentHash::new([0; 32]),
        }
    });
    let compiled = vc_compiler::compile(vc_compiler::CompileInput { files: files.to_vec(), ..Default::default() });
    assert!(compiled.diagnostics.iter().all(|found| found.code != vc_diagnostics::Code::V1019), "no old spelling");
    assert!(file(&changes, "vibranium.config.yaml").contains("orderUrl: grpc://localhost:50051"));
    assert_eq!(changes.titles[0], format!("Import 4 apis from {AT}"));
    assert!(changes.titles.iter().any(|title| title.contains("grpc://localhost:50051")), "{:?}", changes.titles);
}

#[tokio::test]
async fn an_id_names_the_api_file() {
    let given = ImportRequest { file_id: Some("orders".to_owned()), ..request(AT) };
    let changes = engine(&[("vibranium.config.yaml", CONFIG), (AT, PROTO)], vec![]).import(&given).await.unwrap();
    let api = file(&changes, "services/orders/orders.api.yaml");
    assert!(api.starts_with("# ") && !api.contains("\nid: orders\n"), "{api}");
}

#[tokio::test]
async fn the_proto_roots_of_the_config_are_where_the_proto_and_its_imports_are_read() {
    let config = format!("{CONFIG}grpc:\n  protoRoots: [vendor, api]\n");
    let shop = "syntax = \"proto3\";\npackage shop;\nimport \"orders/v1/orders.proto\";\n\
                service Shop { rpc Find(orders.v1.GetOrderRequest) returns (orders.v1.Order); }\n";
    let files = [
        ("vibranium.config.yaml", config.as_str()),
        ("vendor/orders/v1/orders.proto", PROTO),
        ("api/shop.proto", shop),
    ];
    let changes = engine(&files, vec![]).import(&request("api/shop.proto")).await.unwrap();
    let api = file(&changes, "services/shop/shop.api.yaml");
    assert!(api.contains("  service: shop.Shop\n  proto: shop.proto\n"), "{api}");
}

#[tokio::test]
async fn a_proto_under_no_root_is_refused_naming_the_roots() {
    let (reason, help) = refusal(
        engine(&[("vibranium.config.yaml", CONFIG), ("orders.proto", PROTO)], vec![])
            .import(&request("orders.proto"))
            .await,
    );
    assert_eq!(reason, "orders.proto: it is under no proto root; `grpc.protoRoots` is proto");
    assert!(help.contains("grpc://host:port"), "{help}");
}

#[tokio::test]
async fn a_proto_that_does_not_build_is_refused() {
    let broken = "syntax = \"proto3\";\nmessage {";
    let (reason, _) = refusal(
        engine(&[("vibranium.config.yaml", CONFIG), ("proto/bad.proto", broken)], vec![])
            .import(&request("proto/bad.proto"))
            .await,
    );
    assert!(reason.starts_with("proto/bad.proto: "), "{reason}");
}

#[tokio::test]
async fn a_pasted_text_and_a_header_are_refused_before_anything_is_read() {
    let engine = engine(&[("vibranium.config.yaml", CONFIG), (AT, PROTO)], vec![]);
    let pasted = ImportRequest { text: Some(PROTO.to_owned()), ..request(AT) };
    assert!(refusal(engine.import(&pasted).await).0.contains("not a pasted text"));
    let header = vec![("x-team".to_owned(), "a".to_owned())];
    let header = ImportRequest { headers: header, ..request("grpc://localhost:7000") };
    assert_eq!(refusal(engine.import(&header).await).0, "a gRPC import sends no `--header`");
}

fn unimplemented() -> HttpResponse {
    let mut trailers = HeaderMap::new();
    drop(trailers.insert("grpc-status", HeaderValue::from_static("12")));
    HttpResponse { trailers, ..status(200) }
}

#[tokio::test]
async fn a_server_without_reflection_is_refused_with_v5136() {
    let engine = engine(&[("vibranium.config.yaml", CONFIG)], vec![unimplemented(), unimplemented()]);
    let (reason, help) = refusal(engine.import(&request("grpc://admin:pw@orders.test:7000")).await);
    assert!(reason.starts_with("V5136: the server orders.test:7000 does not support gRPC reflection"), "{reason}");
    assert!(!reason.contains("pw"), "{reason}");
    assert_eq!(help, "start the server with reflection on, or import its `.proto` from the project");
}
