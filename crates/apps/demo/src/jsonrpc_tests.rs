use axum::Router;
use axum::body::{self, Body};
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::router;
use crate::testing::send;

/// The status and answer of `body` posted to `/rpc`.
async fn post(app: &Router, body: &str) -> (StatusCode, Value) {
    send(app, Method::POST, "/rpc", body).await
}

/// The answer of `body`, which must be `200`.
async fn answer(app: &Router, body: Value) -> Value {
    let (status, answered) = post(app, &body.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    answered
}

/// The answer of a call to `method` with `params`, with the ID `1`.
async fn call(app: &Router, method: &str, params: Value) -> Value {
    answer(app, json!({"jsonrpc": "2.0", "method": method, "params": params, "id": 1})).await
}

/// The JSON-RPC error answer with `code`, `message` and `data` to the request `id`.
fn failed(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut error = json!({"code": code, "message": message});
    if let Some(data) = data {
        error["data"] = data;
    }
    let mut answer = json!({"jsonrpc": "2.0", "error": error});
    answer["id"] = id;
    answer
}

/// The status, content type and raw body of `body` sent to `/rpc` with `method`.
async fn raw(method: Method, body: &str) -> (StatusCode, Option<String>, Vec<u8>) {
    let request = Request::builder().method(method).uri("/rpc").body(Body::from(body.to_owned())).unwrap();
    let response = router().oneshot(request).await.unwrap();
    let status = response.status();
    let kind = response.headers().get(header::CONTENT_TYPE).map(|kind| kind.to_str().unwrap().to_owned());
    (status, kind, body::to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
}

#[tokio::test]
async fn users_get_reads_a_user_by_a_text_or_number_id() {
    let app = router();
    let grace = json!({"jsonrpc": "2.0", "result": {"id": "2", "name": "Grace Hopper"}, "id": 1});
    assert_eq!(call(&app, "users.get", json!({"id": "2"})).await, grace);
    assert_eq!(call(&app, "users.get", json!({"id": 2})).await, grace);
    let named = answer(&app, json!({"jsonrpc": "2.0", "method": "users.get", "params": {"id": 1}, "id": "a"})).await;
    assert_eq!(named, json!({"jsonrpc": "2.0", "result": {"id": "1", "name": "Ada Lovelace"}, "id": "a"}));
}

#[tokio::test]
async fn users_get_for_no_such_user_is_an_error_naming_the_id() {
    let app = router();
    for id in [json!("9"), json!("03"), json!("x"), json!(9), json!(-1), json!(1.5)] {
        let missing = call(&app, "users.get", json!({"id": id})).await;
        assert_eq!(missing, failed(json!(1), -32001, "No such user", Some(json!({"id": id}))), "{id}");
    }
}

#[tokio::test]
async fn users_list_lists_every_user_in_id_order_or_the_first_few() {
    let app = router();
    let both = json!([{"id": "1", "name": "Ada Lovelace"}, {"id": "2", "name": "Grace Hopper"}]);
    let listed = answer(&app, json!({"jsonrpc": "2.0", "method": "users.list", "id": 1})).await;
    assert_eq!(listed["result"], both);
    assert_eq!(call(&app, "users.list", json!({})).await["result"], both);
    assert_eq!(call(&app, "users.list", json!({"limit": null})).await["result"], both);
    assert_eq!(
        call(&app, "users.list", json!({"limit": 1})).await["result"],
        json!([{"id": "1", "name": "Ada Lovelace"}])
    );
    assert_eq!(call(&app, "users.list", json!({"limit": 0})).await["result"], json!([]));
}

#[tokio::test]
async fn users_create_adds_a_user_to_the_store_users_serves() {
    let app = router();
    let made = call(&app, "users.create", json!({"name": "Alan Turing", "email": "alan@example.com"})).await;
    let alan = json!({"id": "3", "name": "Alan Turing", "email": "alan@example.com"});
    assert_eq!(made, json!({"jsonrpc": "2.0", "result": alan, "id": 1}));
    assert_eq!(send(&app, Method::GET, "/users/3", "").await, (StatusCode::OK, alan));
    let unnamed = call(&app, "users.create", json!({"email": "b@example.com", "role": "admin"})).await;
    assert_eq!(unnamed["result"], json!({"id": "4", "name": "someone", "email": "b@example.com", "role": "admin"}));
}

#[tokio::test]
async fn users_create_refuses_an_invalid_user_as_invalid_params_with_the_reason() {
    let app = router();
    let cases = [
        (json!({"name": "No Email"}), "a user needs an email"),
        (json!({"email": "a@example.com", "name": 5}), "a user's `name` is text"),
        (json!({"email": "a@example.com", "role": "owner"}), "a user's `role` is one of admin, member"),
    ];
    for (params, reason) in cases {
        let refused = call(&app, "users.create", params).await;
        assert_eq!(refused, failed(json!(1), -32602, "Invalid params", Some(json!({"reason": reason}))));
    }
    assert_eq!(send(&app, Method::GET, "/users/3", "").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn params_of_the_wrong_shape_are_invalid_params() {
    let app = router();
    let cases = [
        ("users.get", Some(json!([1])), "the input is a JSON object with an `id`"),
        ("users.get", None, "the input is a JSON object with an `id`"),
        ("users.get", Some(json!({})), "`id` is text or a number"),
        ("users.get", Some(json!({"id": true})), "`id` is text or a number"),
        ("users.list", Some(json!([1])), "the input is a JSON object, with an optional `limit`"),
        ("users.list", Some(json!({"limit": "2"})), "`limit` is a whole number, 0 or more"),
        ("users.create", None, "the input is a JSON object with an `email`"),
    ];
    for (method, params, reason) in cases {
        let mut request = json!({"jsonrpc": "2.0", "method": method, "id": 7});
        if let Some(params) = params {
            request["params"] = params;
        }
        let refused = answer(&app, request).await;
        assert_eq!(refused, failed(json!(7), -32602, "Invalid params", Some(json!({"reason": reason}))), "{method}");
    }
}

#[tokio::test]
async fn a_body_that_is_not_json_is_a_parse_error_with_a_null_id() {
    let app = router();
    for body in ["", "{\"jsonrpc\": \"2.0\", \"method\"", "nope"] {
        assert_eq!(
            post(&app, body).await,
            (StatusCode::OK, failed(Value::Null, -32700, "Parse error", None)),
            "{body}"
        );
    }
}

#[tokio::test]
async fn a_request_that_is_not_a_valid_request_object_is_an_invalid_request() {
    let app = router();
    let cases = [
        (json!({"method": "users.list", "id": 1}), json!(1)),
        (json!({"jsonrpc": "1.0", "method": "users.list", "id": "a"}), json!("a")),
        (json!({"jsonrpc": 2.0, "method": "users.list", "id": 1}), json!(1)),
        (json!({"jsonrpc": "2.0", "method": 5, "id": 1}), json!(1)),
        (json!({"jsonrpc": "2.0", "id": 1}), json!(1)),
        (json!({"jsonrpc": "2.0", "method": "users.list", "params": "x", "id": 1}), json!(1)),
        (json!({"jsonrpc": "2.0", "method": "users.list", "id": {}}), Value::Null),
        (json!({"jsonrpc": "2.0", "method": 5}), Value::Null),
        (json!(1), Value::Null),
        (json!("users.list"), Value::Null),
    ];
    for (request, id) in cases {
        assert_eq!(answer(&app, request.clone()).await, failed(id, -32600, "Invalid Request", None), "{request}");
    }
}

#[tokio::test]
async fn an_unknown_method_is_method_not_found_naming_it() {
    let app = router();
    let unknown = call(&app, "users.delete", json!({"id": "1"})).await;
    assert_eq!(unknown, failed(json!(1), -32601, "Method not found", Some(json!({"method": "users.delete"}))));
}

#[tokio::test]
async fn a_batch_is_answered_in_request_order_without_its_notifications() {
    let app = router();
    let batch = json!([
        {"jsonrpc": "2.0", "method": "users.create", "params": {"email": "c@example.com"}, "id": "first"},
        {"jsonrpc": "2.0", "method": "users.get", "params": {"id": "9"}, "id": 2},
        {"jsonrpc": "2.0", "method": "users.create", "params": {"email": "d@example.com"}},
        1,
        {"jsonrpc": "2.0", "method": "users.list", "params": {"limit": 1}, "id": null},
        {"jsonrpc": "2.0", "method": "nope", "id": 3},
    ]);
    let answered = answer(&app, batch).await;
    let expected = json!([
        {"jsonrpc": "2.0", "result": {"id": "3", "name": "someone", "email": "c@example.com"}, "id": "first"},
        failed(json!(2), -32001, "No such user", Some(json!({"id": "9"}))),
        failed(Value::Null, -32600, "Invalid Request", None),
        {"jsonrpc": "2.0", "result": [{"id": "1", "name": "Ada Lovelace"}], "id": null},
        failed(json!(3), -32601, "Method not found", Some(json!({"method": "nope"}))),
    ]);
    assert_eq!(answered, expected);
    let (_, made) = send(&app, Method::GET, "/users/4", "").await;
    assert_eq!(made["email"], "d@example.com", "a notification in a batch still runs");
}

#[tokio::test]
async fn an_empty_batch_is_one_invalid_request_and_not_an_array() {
    let app = router();
    assert_eq!(post(&app, "[]").await, (StatusCode::OK, failed(Value::Null, -32600, "Invalid Request", None)));
}

#[tokio::test]
async fn notifications_get_no_answer_but_still_run() {
    let notify = json!({"jsonrpc": "2.0", "method": "users.create", "params": {"email": "n@example.com"}});
    let (status, _, body) = raw(Method::POST, &notify.to_string()).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Vec::new()));
    let unknown = json!({"jsonrpc": "2.0", "method": "nope"});
    let batch = json!([notify, unknown]).to_string();
    let (status, _, body) = raw(Method::POST, &batch).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Vec::new()));
    let app = router();
    post(&app, &notify.to_string()).await;
    assert_eq!(send(&app, Method::GET, "/users/3", "").await.1["email"], "n@example.com");
}

#[tokio::test]
async fn every_answer_with_a_body_is_json_and_only_post_is_served() {
    for body in ["nope", r#"{"jsonrpc":"2.0","method":"users.list","id":1}"#, "[]"] {
        let (status, kind, _) = raw(Method::POST, body).await;
        assert_eq!((status, kind.as_deref()), (StatusCode::OK, Some("application/json")), "{body}");
    }
    for method in [Method::GET, Method::PUT, Method::DELETE] {
        assert_eq!(raw(method.clone(), "").await.0, StatusCode::METHOD_NOT_ALLOWED, "{method}");
    }
}
