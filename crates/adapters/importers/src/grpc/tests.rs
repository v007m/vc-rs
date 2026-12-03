use indexmap::IndexMap;
use serde_json::json;
use vc_interfaces::{DraftGrpc, DraftRpc, ImportDraft, ImportError, ImportNote, ImportOptions, ImportSource, Importer};

use super::GrpcImporter;
use super::fixture::{ORDERS, compiled};

const TWO: &str = r#"
syntax = "proto3";
package shop.v1;
message Ping { string id = 1; }
service UserService { rpc GetUser(Ping) returns (Ping); }
service User { rpc ListUsers(Ping) returns (Ping); }
"#;

fn proto(name: &'static str, text: &'static str) -> ImportSource {
    ImportSource { location: name.to_owned(), bytes: compiled(&[(name, text)], name) }
}

fn reflected(url: &str) -> ImportSource {
    ImportSource { location: url.to_owned(), bytes: compiled(&[("orders.proto", ORDERS)], "orders.proto") }
}

async fn read(source: &ImportSource, opts: &ImportOptions) -> Result<ImportDraft, ImportError> {
    GrpcImporter.read(source, opts).await
}

fn reason(result: Result<ImportDraft, ImportError>) -> String {
    match result {
        Err(ImportError::Invalid { reason, .. }) => reason,
        other => panic!("expected an invalid import: {other:?}"),
    }
}

fn orders_rpcs() -> Vec<DraftRpc> {
    let rpc = |id: &str, name: &str, body, exchange| DraftRpc {
        id: id.to_owned(),
        rpc: name.to_owned(),
        body,
        exchange,
        ..DraftRpc::default()
    };
    let next = json!({ "receive": { "data": { "match": {} } } });
    let order = json!({ "id": "", "state": "STATE_UNSPECIFIED", "totalCents": "0" });
    vec![
        rpc("getOrder", "GetOrder", Some(json!({ "orderId": "" })), vec![]),
        rpc("watchOrder", "WatchOrder", Some(json!({ "orderId": "" })), vec![next.clone()]),
        rpc("placeOrders", "PlaceOrders", None, vec![json!({ "send": order }), next.clone()]),
        rpc("trackOrders", "TrackOrders", None, vec![json!({ "send": { "orderId": "" } }), next]),
    ]
}

#[tokio::test]
async fn a_proto_drafts_one_api_per_rpc_with_a_placeholder_base_url() {
    let draft = read(&proto("orders.proto", ORDERS), &ImportOptions::default()).await.unwrap();
    let [group] = draft.groups.as_slice() else { panic!("one service: {draft:?}") };
    assert_eq!(group.file_id, "order");
    assert_eq!(group.name.as_deref(), Some("orders.v1.OrderService"));
    assert_eq!(group.base_url.as_deref(), Some("${var.orderUrl}"));
    assert_eq!(group.config_vars, IndexMap::from([("orderUrl".to_owned(), json!("grpc://localhost:50051"))]));
    let grpc = DraftGrpc {
        service: "orders.v1.OrderService".to_owned(),
        proto: Some("orders.proto".to_owned()),
        rpcs: orders_rpcs(),
    };
    assert_eq!(group.grpc, Some(grpc));
    assert!(group.apis.is_empty() && group.tests.is_empty());
}

#[tokio::test]
async fn each_streaming_rpc_and_the_placeholder_get_a_note() {
    let draft = read(&proto("orders.proto", ORDERS), &ImportOptions::default()).await.unwrap();
    let at: Vec<&str> = draft.notes.iter().map(|note| note.at.as_str()).collect();
    assert_eq!(at, ["order#watchOrder", "order#placeOrders", "order#trackOrders", "baseUrl"]);
    assert!(draft.notes[3].message.contains("grpc://localhost:50051"), "{:?}", draft.notes[3]);
}

#[tokio::test]
async fn reflection_drafts_the_server_url_and_no_proto() {
    let draft = read(&reflected("grpc://localhost:7000"), &ImportOptions::default()).await.unwrap();
    let [group] = draft.groups.as_slice() else { panic!("one service: {draft:?}") };
    assert_eq!(group.config_vars, IndexMap::from([("orderUrl".to_owned(), json!("grpc://localhost:7000"))]));
    assert_eq!(group.grpc.as_ref().and_then(|grpc| grpc.proto.clone()), None);
    assert!(draft.notes.iter().all(|note| note.at != "baseUrl"), "{:?}", draft.notes);
}

#[tokio::test]
async fn a_user_and_password_in_the_server_url_are_never_written() {
    let draft = read(&reflected("grpcs://admin:hunter2@orders.example:443"), &ImportOptions::default()).await.unwrap();
    let written = format!("{draft:?}");
    assert!(!written.contains("hunter2") && !written.contains("admin"), "{written}");
    assert_eq!(draft.groups[0].config_vars["orderUrl"], json!("grpcs://orders.example:443"));
    assert!(draft.notes.iter().any(|note| note.message.contains("user and password")), "{:?}", draft.notes);
}

#[tokio::test]
async fn two_services_get_distinct_file_ids() {
    let draft = read(&proto("shop.proto", TWO), &ImportOptions::default()).await.unwrap();
    let ids: Vec<&str> = draft.groups.iter().map(|group| group.file_id.as_str()).collect();
    assert_eq!(ids, ["user", "user2"]);
    assert_eq!(draft.groups[1].base_url.as_deref(), Some("${var.user2Url}"));
}

#[tokio::test]
async fn an_id_names_the_file_of_a_single_service() {
    let opts = ImportOptions { file_id: "orders".to_owned(), ..ImportOptions::default() };
    let draft = read(&proto("orders.proto", ORDERS), &opts).await.unwrap();
    assert_eq!(draft.groups[0].file_id, "orders");
    assert_eq!(draft.groups[0].base_url.as_deref(), Some("${var.ordersUrl}"));
}

#[tokio::test]
async fn an_id_for_several_services_is_refused_naming_them() {
    let opts = ImportOptions { file_id: "shop".to_owned(), ..ImportOptions::default() };
    let reason = reason(read(&proto("shop.proto", TWO), &opts).await);
    assert!(reason.contains("shop.v1.UserService, shop.v1.User"), "{reason}");
}

#[tokio::test]
async fn include_and_only_are_refused() {
    let source = proto("orders.proto", ORDERS);
    for opts in [
        ImportOptions { include: vec!["GetOrder".to_owned()], ..ImportOptions::default() },
        ImportOptions { only: vec!["GetOrder".to_owned()], ..ImportOptions::default() },
    ] {
        assert!(reason(read(&source, &opts).await).contains("`--include` or `--operation`"));
    }
}

#[tokio::test]
async fn a_proto_with_no_service_is_invalid() {
    let source = proto("plain.proto", "syntax = \"proto3\"; package p; message M {}");
    assert_eq!(reason(read(&source, &ImportOptions::default()).await), "it defines no service");
}

#[tokio::test]
async fn reflection_skips_the_reflection_services() {
    let text = "syntax = \"proto3\"; package grpc.reflection.v1; message R {} service ServerReflection { rpc Ask(R) returns (R); }";
    let source =
        ImportSource { location: "grpc://host:1".to_owned(), bytes: compiled(&[("r.proto", text)], "r.proto") };
    assert_eq!(reason(read(&source, &ImportOptions::default()).await), "it defines no service");
}

#[tokio::test]
async fn a_location_the_descriptors_lack_is_invalid() {
    let source = ImportSource { location: "other.proto".to_owned(), ..proto("orders.proto", ORDERS) };
    assert!(reason(read(&source, &ImportOptions::default()).await).contains("no such file"));
}

#[tokio::test]
async fn bytes_that_are_not_descriptors_are_invalid_at_their_location() {
    let source = ImportSource { location: "x.proto".to_owned(), bytes: b"\xff\xff not descriptors".to_vec() };
    let result = read(&source, &ImportOptions::default()).await;
    assert!(matches!(&result, Err(ImportError::Invalid { location, .. }) if location == "x.proto"), "{result:?}");
}

#[tokio::test]
async fn asking_for_tests_notes_that_none_are_drafted() {
    let opts = ImportOptions { tests: true, ..ImportOptions::default() };
    let draft = read(&proto("orders.proto", ORDERS), &opts).await.unwrap();
    let note = ImportNote {
        at: "orders.proto".to_owned(),
        message: "a gRPC import drafts no tests; call the apis from a test file".to_owned(),
    };
    assert!(draft.notes.contains(&note), "{:?}", draft.notes);
}

#[tokio::test]
async fn the_same_draft_on_every_read() {
    let source = proto("orders.proto", ORDERS);
    let first = read(&source, &ImportOptions::default()).await.unwrap();
    assert_eq!(read(&source, &ImportOptions::default()).await.unwrap(), first);
}

#[test]
fn it_reads_descriptors_not_text() {
    assert!(GrpcImporter.reads_descriptors());
    assert!(!GrpcImporter.reads_folders());
}
