use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::Program;
use vc_testkit::ScriptedRandom;

use super::{Call, Done, Op, Plan, Store};
use crate::mock_fixture::{api, program};
use crate::mock_routes::{Route, Routes};

const USERS: &str = r"baseUrl: ${var.baseUrl}
vars: {userId: 1}
apis:
  - id: list
    path: /users
  - id: create
    method: POST
    path: /users
    save:
      userId: ${response.body.userId}
  - id: get
    path: /users/${var.userId}
  - id: update
    method: PATCH
    path: /users/${var.userId}
  - id: replace
    method: PUT
    path: /users/${var.userId}
  - id: remove
    method: DELETE
    path: /users/${var.userId}
  - id: search
    method: POST
    path: /search
  - id: posts
    path: /users/${var.userId}/posts
";

const OTHER: &str = r"baseUrl: ${var.baseUrl}
vars: {orderId: 1}
apis:
  - id: get
    path: /users/${var.orderId}
";

fn plan(program: &Program) -> Plan {
    let routes = program.apis.values().map(Route::of).collect();
    Plan::new(program, &Routes::new(routes))
}

fn op(program: &Program, plan: &Plan, id: &str) -> Option<(usize, Op)> {
    plan.ops.get(&api(program, id).id).copied()
}

#[test]
fn a_create_and_an_item_route_in_one_file_make_a_resource_with_its_list() {
    let program = program(USERS, &[("services/orders/orders.api.yaml", OTHER.as_bytes())]);
    let plan = plan(&program);
    let ids = ["create", "list", "get", "update", "replace", "remove"].map(|id| format!("users#{id}"));
    let made = [Op::Create, Op::List, Op::Read, Op::Merge, Op::Replace, Op::Remove].map(|made| Some((0, made)));
    assert_eq!(ids.map(|id| op(&program, &plan, &id)), made);
    assert_eq!(["users#search", "users#posts", "orders#get"].map(|id| op(&program, &plan, id)), [None; 3]);
    assert_eq!(plan.id_fields, ["userId"]);
}

#[test]
fn a_create_with_no_item_route_is_no_resource_and_the_id_field_defaults_to_id() {
    let file = "baseUrl: ${var.baseUrl}\nvars: {id: 1}\napis:\n  - id: create\n    method: POST\n    path: /a\n  - id: list\n    path: /a\n";
    assert!(plan(&program(file, &[])).ops.is_empty());
    let file = "baseUrl: ${var.baseUrl}\nvars: {id: 1}\napis:\n  - id: create\n    method: POST\n    path: /a\n  - id: one\n    path: /a/${var.id}\n";
    assert_eq!(plan(&program(file, &[])).id_fields, ["id"]);
}

fn store(field: &str) -> Store {
    Store::spawn(vec![field.to_owned()], Arc::new(ScriptedRandom::seeded(3)))
}

fn call(op: Op, key: Option<&str>, sent: Option<Value>, made: Option<Value>) -> Call {
    Call { resource: 0, op, key: key.map(str::to_owned), sent, made }
}

fn item(done: Done) -> Value {
    match done {
        Done::Item(item) => item,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn creates_number_ids_in_turn_and_keeps_an_id_the_request_sends() {
    let store = store("id");
    let first = item(store.ask(call(Op::Create, None, None, Some(json!({"id": 50, "name": "a"})))).await);
    assert_eq!(first, json!({"id": 1, "name": "a"}));
    let second = item(store.ask(call(Op::Create, None, None, Some(json!({"id": 51})))).await);
    assert_eq!(second["id"], 2);
    let sent = json!({"id": "mine"});
    let given = item(store.ask(call(Op::Create, None, Some(sent), Some(json!({"id": 9})))).await);
    assert_eq!(given["id"], "mine");
    let listed = store.ask(call(Op::List, None, None, None)).await;
    assert_eq!(listed, Done::Items(vec![first, second, given]));
}

#[tokio::test]
async fn a_client_number_id_moves_the_next_id_past_it_and_a_duplicate_is_taken() {
    let store = store("id");
    let generated = Some(json!({"id": 50}));
    let given = item(store.ask(call(Op::Create, None, Some(json!({"id": 2})), generated.clone())).await);
    let first = item(store.ask(call(Op::Create, None, None, generated.clone())).await);
    let second = item(store.ask(call(Op::Create, None, None, generated.clone())).await);
    let ids = [&given, &first, &second].map(|made| made["id"].clone());
    assert_eq!(ids, [json!(2), json!(3), json!(4)]);
    let again = store.ask(call(Op::Create, None, Some(json!({"id": 2})), generated)).await;
    assert_eq!(again, Done::Taken("2".to_owned()));
    assert_eq!(store.ask(call(Op::List, None, None, None)).await, Done::Items(vec![given, first, second]));
}

#[tokio::test]
async fn a_generated_number_skips_an_id_a_client_took_as_text() {
    let store = store("id");
    let generated = Some(json!({"id": 50}));
    store.ask(call(Op::Create, None, Some(json!({"id": "1"})), generated.clone())).await;
    assert_eq!(item(store.ask(call(Op::Create, None, None, generated)).await)["id"], 2);
}

#[tokio::test]
async fn a_text_id_is_a_uuid() {
    let store = store("userId");
    let made = item(store.ask(call(Op::Create, None, None, Some(json!({"userId": "x"})))).await);
    let id = made["userId"].as_str().unwrap();
    assert_eq!(id.len(), 36);
    assert_eq!(item(store.ask(call(Op::Read, Some(id), None, None)).await), made);
}

#[tokio::test]
async fn reads_replaces_merges_and_removes_and_a_missing_item_is_missing() {
    let store = store("id");
    store.ask(call(Op::Create, None, None, Some(json!({"id": 1, "name": "a", "age": 3})))).await;
    let merged = item(store.ask(call(Op::Merge, Some("1"), Some(json!({"age": 4})), None)).await);
    assert_eq!(merged, json!({"id": 1, "name": "a", "age": 4}));
    let replaced = item(store.ask(call(Op::Replace, Some("1"), Some(json!({"name": "b"})), None)).await);
    assert_eq!(replaced, json!({"id": 1, "name": "b"}));
    assert_eq!(store.ask(call(Op::Remove, Some("1"), None, None)).await, Done::Gone);
    assert_eq!(store.ask(call(Op::Read, Some("1"), None, None)).await, Done::Missing);
    assert_eq!(store.ask(call(Op::Remove, Some("1"), None, None)).await, Done::Missing);
    assert_eq!(store.ask(call(Op::Merge, Some("7"), Some(json!({})), None)).await, Done::Missing);
}

#[tokio::test]
async fn an_empty_store_lists_nothing() {
    assert_eq!(store("id").ask(call(Op::List, None, None, None)).await, Done::Items(vec![]));
    assert_eq!(store("id").ask(call(Op::Read, Some("1"), None, None)).await, Done::Missing);
}
