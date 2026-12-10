use std::fmt::Write as _;

use axum::Router;
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::router;
use crate::testing::send;

/// `input` percent-encoded, as a `?input=` value.
fn encoded(input: &Value) -> String {
    let mut text = String::new();
    for byte in input.to_string().bytes() {
        if byte.is_ascii_alphanumeric() {
            text.push(char::from(byte));
        } else {
            write!(text, "%{byte:02X}").unwrap();
        }
    }
    text
}

/// The status and answer of the query `procedure` with `input`, sent as tRPC clients send it.
async fn query(app: &Router, procedure: &str, input: Option<Value>) -> (StatusCode, Value) {
    let input = input.map(|input| format!("?input={}", encoded(&input))).unwrap_or_default();
    let path = format!("/trpc/{procedure}{input}");
    send(app, Method::GET, &path, "").await
}

/// The status and answer of the mutation `procedure` with `body` as its input.
async fn mutate(app: &Router, procedure: &str, body: &str) -> (StatusCode, Value) {
    send(app, Method::POST, &format!("/trpc/{procedure}"), body).await
}

/// A `200` with `data`.
fn ok(data: Value) -> (StatusCode, Value) {
    let mut answer = json!({"result": {}});
    answer["result"]["data"] = data;
    (StatusCode::OK, answer)
}

/// A tRPC error answer: `status` with `message`, the JSON-RPC `code` and the tRPC `name`.
fn refused(status: StatusCode, (code, name): (i64, &str), message: &str, path: &str) -> (StatusCode, Value) {
    let data = json!({"code": name, "httpStatus": status.as_u16(), "path": path});
    (status, json!({"error": {"message": message, "code": code, "data": data}}))
}

const BAD_REQUEST: (i64, &str) = (-32600, "BAD_REQUEST");
const NOT_FOUND: (i64, &str) = (-32004, "NOT_FOUND");
const METHOD_NOT_SUPPORTED: (i64, &str) = (-32005, "METHOD_NOT_SUPPORTED");

#[tokio::test]
async fn by_id_reads_a_user_by_a_text_or_number_id() {
    let app = router();
    let grace = json!({"id": "2", "name": "Grace Hopper"});
    assert_eq!(query(&app, "users.byId", Some(json!({"id": "2"}))).await, ok(grace.clone()));
    assert_eq!(query(&app, "users.byId", Some(json!({"id": 2}))).await, ok(grace));
}

#[tokio::test]
async fn by_id_for_no_such_user_is_not_found() {
    let app = router();
    for id in [json!("9"), json!("03"), json!(9)] {
        let missing = query(&app, "users.byId", Some(json!({"id": id}))).await;
        assert_eq!(missing, refused(StatusCode::NOT_FOUND, NOT_FOUND, "No such user", "users.byId"), "{id}");
    }
}

#[tokio::test]
async fn list_lists_every_user_in_id_order_or_the_first_few() {
    let app = router();
    let both = json!([{"id": "1", "name": "Ada Lovelace"}, {"id": "2", "name": "Grace Hopper"}]);
    assert_eq!(query(&app, "users.list", None).await, ok(both.clone()));
    assert_eq!(query(&app, "users.list", Some(json!({}))).await, ok(both.clone()));
    assert_eq!(query(&app, "users.list", Some(Value::Null)).await, ok(both));
    let first = query(&app, "users.list", Some(json!({"limit": 1}))).await;
    assert_eq!(first, ok(json!([{"id": "1", "name": "Ada Lovelace"}])));
}

#[tokio::test]
async fn create_adds_a_user_to_the_store_users_serves() {
    let app = router();
    let made = mutate(&app, "users.create", r#"{"name": "Alan Turing", "email": "alan@example.com"}"#).await;
    let alan = json!({"id": "3", "name": "Alan Turing", "email": "alan@example.com"});
    assert_eq!(made, ok(alan.clone()));
    assert_eq!(send(&app, Method::GET, "/users/3", "").await, (StatusCode::OK, alan.clone()));
    assert_eq!(query(&app, "users.byId", Some(json!({"id": "3"}))).await, ok(alan));
}

#[tokio::test]
async fn an_input_that_is_not_json_or_not_the_right_shape_is_a_bad_request() {
    let app = router();
    let bad = |message: &str, path: &str| refused(StatusCode::BAD_REQUEST, BAD_REQUEST, message, path);
    let not_json = send(&app, Method::GET, "/trpc/users.byId?input=nope", "").await;
    assert_eq!(not_json, bad("`input` is not JSON", "users.byId"));
    assert_eq!(mutate(&app, "users.create", "{").await, bad("the body is not JSON", "users.create"));
    let cases = [
        ("users.byId", None, "the input is a JSON object with an `id`"),
        ("users.byId", Some(json!({})), "`id` is text or a number"),
        ("users.list", Some(json!([1])), "the input is a JSON object, with an optional `limit`"),
        ("users.list", Some(json!({"limit": -1})), "`limit` is a whole number, 0 or more"),
    ];
    for (procedure, input, message) in cases {
        assert_eq!(query(&app, procedure, input).await, bad(message, procedure), "{procedure}");
    }
    assert_eq!(
        mutate(&app, "users.create", "").await,
        bad("the input is a JSON object with an `email`", "users.create")
    );
    let invalid = mutate(&app, "users.create", r#"{"email": "a@example.com", "role": "owner"}"#).await;
    assert_eq!(invalid, bad("a user's `role` is one of admin, member", "users.create"));
    assert_eq!(send(&app, Method::GET, "/users/3", "").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_unknown_procedure_is_not_found() {
    let app = router();
    for (method, procedure) in
        [(Method::GET, "users.delete"), (Method::POST, "users"), (Method::GET, "users.byId,users.list")]
    {
        let message = format!("No procedure found on path \"{procedure}\"");
        let missing = send(&app, method, &format!("/trpc/{procedure}"), "").await;
        assert_eq!(missing, refused(StatusCode::NOT_FOUND, NOT_FOUND, &message, procedure), "{procedure}");
    }
}

#[tokio::test]
async fn a_query_is_get_only_and_a_mutation_post_only() {
    let app = router();
    let unsupported =
        |message: &str, path: &str| refused(StatusCode::METHOD_NOT_ALLOWED, METHOD_NOT_SUPPORTED, message, path);
    let posted = mutate(&app, "users.byId", r#"{"id": "1"}"#).await;
    assert_eq!(posted, unsupported("Unsupported POST-request to query procedure at path \"users.byId\"", "users.byId"));
    let got = query(&app, "users.create", Some(json!({"email": "a@example.com"}))).await;
    assert_eq!(
        got,
        unsupported("Unsupported GET-request to mutation procedure at path \"users.create\"", "users.create")
    );
    let deleted = send(&app, Method::DELETE, "/trpc/users.list", "").await;
    assert_eq!(
        deleted,
        unsupported("Unsupported DELETE-request to query procedure at path \"users.list\"", "users.list")
    );
    assert_eq!(send(&app, Method::GET, "/users/3", "").await.0, StatusCode::NOT_FOUND);
}
