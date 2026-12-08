use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::{SCHEMA, USER_FIELDS};
use crate::router;
use crate::testing::send;

/// The status and answer of `query` with `variables`.
async fn ask(app: &Router, query: &str, variables: Value) -> (StatusCode, Value) {
    let body = json!({"query": query, "variables": variables}).to_string();
    send(app, Method::POST, "/graphql", &body).await
}

/// The answer of `query`, which must be `200`.
async fn answer(app: &Router, query: &str) -> Value {
    let (status, answered) = ask(app, query, Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    answered
}

/// The one error of the `400` answer to `query`: its code and message.
async fn refusal(app: &Router, query: &str, variables: Value) -> (String, String) {
    let (status, refused) = ask(app, query, variables).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let error = &refused["errors"][0];
    assert_eq!(refused["errors"].as_array().map(Vec::len), Some(1), "{refused}");
    assert!(refused.get("data").is_none(), "{refused}");
    (error["extensions"]["code"].as_str().unwrap().to_owned(), error["message"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn user_reads_one_user_by_id() {
    let app = router();
    let found = answer(&app, r#"{ user(id: "2") { id name email role } }"#).await;
    let grace = json!({"id": "2", "name": "Grace Hopper", "email": null, "role": null});
    assert_eq!(found, json!({"data": {"user": grace}}));
    assert_eq!(answer(&app, "{ user(id: 1) { name } }").await, json!({"data": {"user": {"name": "Ada Lovelace"}}}));
}

#[tokio::test]
async fn a_user_that_is_not_there_is_null_without_an_error() {
    let app = router();
    for id in ["9", "03", "x", "-1"] {
        let found = answer(&app, &format!(r#"{{ user(id: "{id}") {{ id }} }}"#)).await;
        assert_eq!(found, json!({"data": {"user": null}}), "{id}");
    }
}

#[tokio::test]
async fn users_lists_every_user_in_id_order_or_the_first_few() {
    let app = router();
    let all = answer(&app, "{ users { id name } }").await;
    let both = json!([{"id": "1", "name": "Ada Lovelace"}, {"id": "2", "name": "Grace Hopper"}]);
    assert_eq!(all, json!({"data": {"users": both}}));
    let first = answer(&app, "{ users(limit: 1) { id } }").await;
    assert_eq!(first, json!({"data": {"users": [{"id": "1"}]}}));
    assert_eq!(answer(&app, "{ users(limit: 0) { id } }").await, json!({"data": {"users": []}}));
}

#[tokio::test]
async fn aliases_and_typename_shape_the_answer() {
    let app = router();
    let found = answer(&app, r"{ ada: user(id: 1) { who: name kind: __typename } grace: user(id: 2) { id } }").await;
    let expected = json!({"ada": {"who": "Ada Lovelace", "kind": "User"}, "grace": {"id": "2"}});
    assert_eq!(found, json!({"data": expected}));
}

#[tokio::test]
async fn variables_fill_arguments_and_defaults_apply() {
    let app = router();
    let query = "query Look($id: ID!, $limit: Int = 1) { user(id: $id) { name } users(limit: $limit) { id } }";
    let (status, found) = ask(&app, query, json!({"id": "2"})).await;
    let expected = json!({"user": {"name": "Grace Hopper"}, "users": [{"id": "1"}]});
    assert_eq!((status, found), (StatusCode::OK, json!({"data": expected})));
    let (_, found) = ask(&app, query, json!({"id": 1, "limit": 2})).await;
    assert_eq!(found["data"]["user"]["name"], "Ada Lovelace", "a number is a fine ID");
    assert_eq!(found["data"]["users"].as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn create_user_adds_a_user_the_users_routes_and_queries_see() {
    let app = router();
    let made =
        r#"mutation { createUser(name: "Katherine", email: "k@example.com", role: admin) { id name email role } }"#;
    let created = answer(&app, made).await;
    let katherine = json!({"id": "3", "name": "Katherine", "email": "k@example.com", "role": "admin"});
    assert_eq!(created, json!({"data": {"createUser": katherine}}));
    assert_eq!(answer(&app, r#"{ user(id: "3") { name } }"#).await["data"]["user"]["name"], "Katherine");
    assert_eq!(send(&app, Method::GET, "/users/3", "").await, (StatusCode::OK, katherine));
    assert_eq!(send(&app, Method::DELETE, "/users/3", "").await.0, StatusCode::NO_CONTENT);
    assert_eq!(answer(&app, r#"{ user(id: "3") { id } }"#).await["data"]["user"], Value::Null, "deleted over REST");
}

#[tokio::test]
async fn a_user_made_over_rest_is_seen_by_graphql() {
    let app = router();
    let (_, made) = send(&app, Method::POST, "/users", r#"{"name": "Ada", "email": "a@example.com"}"#).await;
    let query = format!(r#"{{ user(id: "{}") {{ email }} }}"#, made["id"].as_str().unwrap());
    assert_eq!(answer(&app, &query).await["data"]["user"]["email"], "a@example.com");
}

#[tokio::test]
async fn create_user_without_a_name_is_called_someone() {
    let app = router();
    let created = answer(&app, r#"mutation { createUser(email: "n@example.com") { name } }"#).await;
    assert_eq!(created["data"]["createUser"]["name"], "someone");
}

#[tokio::test]
async fn create_user_with_an_unknown_role_is_an_error_and_a_null_field() {
    let app = router();
    let created = answer(&app, r#"mutation { made: createUser(email: "n@example.com", role: boss) { id } }"#).await;
    assert_eq!(created["data"], json!({"made": null}));
    let error = &created["errors"][0];
    assert_eq!(error["extensions"]["code"], "BAD_USER_INPUT");
    assert_eq!((error["path"].clone(), created["errors"].as_array().map(Vec::len)), (json!(["made"]), Some(1)));
    assert!(error["message"].as_str().unwrap().contains("admin, member"), "{error}");
    assert_eq!(answer(&app, "{ users { id } }").await["data"]["users"].as_array().map(Vec::len), Some(2), "none made");
}

#[tokio::test]
async fn secret_note_is_forbidden_and_null_and_the_rest_of_the_user_is_answered() {
    let app = router();
    let found = answer(&app, r#"{ user(id: "2") { name secretNote } }"#).await;
    assert_eq!(found["data"], json!({"user": {"name": "Grace Hopper", "secretNote": null}}));
    let errors = found["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{found}");
    assert_eq!(errors[0]["extensions"]["code"], "FORBIDDEN");
    assert_eq!(errors[0]["path"], json!(["user", "secretNote"]));
    assert!(errors[0]["message"].as_str().unwrap().contains("not allowed"), "{found}");
}

#[tokio::test]
async fn secret_note_errors_say_where_it_was_asked_for() {
    let app = router();
    let found = answer(&app, "{ users { id hidden: secretNote } }").await;
    let paths: Vec<&Value> = found["errors"].as_array().unwrap().iter().map(|error| &error["path"]).collect();
    assert_eq!(paths, [&json!(["users", 0, "hidden"]), &json!(["users", 1, "hidden"])]);
    assert_eq!(found["data"]["users"][1], json!({"id": "2", "hidden": null}));
    let created = answer(&app, r#"mutation { createUser(email: "a@b.c") { secretNote } }"#).await;
    assert_eq!(created["errors"][0]["path"], json!(["createUser", "secretNote"]));
}

#[tokio::test]
async fn a_document_that_does_not_parse_is_400_with_a_parse_code() {
    let (code, message) = refusal(&router(), "{ user(id: 1 { id } }", Value::Null).await;
    assert_eq!(code, "GRAPHQL_PARSE_FAILED");
    assert!(message.contains("expected"), "{message}");
    let (code, message) = refusal(&router(), "{ users { ...All } }", Value::Null).await;
    assert_eq!((code.as_str(), message.contains("fragments")), ("GRAPHQL_PARSE_FAILED", true));
}

#[tokio::test]
async fn a_document_that_does_not_fit_the_schema_is_400_with_a_validation_code() {
    let app = router();
    let cases = [
        ("{ nobody(id: 1) { id } }", "Cannot query field \"nobody\" on type \"Query\"."),
        ("mutation { user(id: 1) { id } }", "Cannot query field \"user\" on type \"Mutation\"."),
        ("{ user(id: 1) { nickname } }", "Cannot query field \"nickname\" on type \"User\"."),
        ("{ user { id } }", "argument \"id\" is required"),
        ("{ user(id: 1, extra: 2) { id } }", "Unknown argument \"extra\"."),
        ("{ user(id: 1) }", "must have a selection of subfields"),
        ("{ user(id: 1) { id { id } } }", "has no subfields"),
        ("{ user(id: 1) { id(x: 1) } }", "takes no arguments"),
        ("mutation { createUser { id } }", "argument \"email\" is required"),
        ("query A { users { id } } query B { users { id } }", "Must provide an operation name"),
    ];
    for (query, expected) in cases {
        let (code, message) = refusal(&app, query, Value::Null).await;
        assert_eq!(code, "GRAPHQL_VALIDATION_FAILED", "{query}");
        assert!(message.contains(expected), "{query}: {message}");
    }
}

#[tokio::test]
async fn a_variable_the_operation_does_not_declare_is_a_validation_error() {
    let app = router();
    for query in ["{ user(id: $id) { id } }", "query Q($other: ID) { user(id: $id) { id } }"] {
        let (code, message) = refusal(&app, query, json!({"id": "1"})).await;
        assert_eq!(code, "GRAPHQL_VALIDATION_FAILED", "{query}");
        assert_eq!(message, "Variable \"$id\" is not defined.", "{query}");
    }
}

#[tokio::test]
async fn an_argument_or_variable_of_the_wrong_kind_is_400_with_bad_user_input() {
    let app = router();
    for query in [
        "{ users(limit: -1) { id } }",
        "{ users(limit: \"2\") { id } }",
        "{ user(id: true) { id } }",
        "{ user(id: 1.5) { id } }",
    ] {
        assert_eq!(refusal(&app, query, Value::Null).await.0, "BAD_USER_INPUT", "{query}");
    }
    let (code, message) = refusal(&app, "query Q($id: ID!) { user(id: $id) { id } }", json!({})).await;
    assert_eq!(
        (code.as_str(), message.as_str()),
        ("BAD_USER_INPUT", "Variable \"$id\" is required, but it was not provided.")
    );
    let (code, _) = refusal(&app, "query Q($n: Int) { users(limit: $n) { id } }", json!({"n": "x"})).await;
    assert_eq!(code, "BAD_USER_INPUT");
}

#[tokio::test]
async fn operation_name_picks_one_of_several_operations() {
    let app = router();
    let query = "query A { user(id: 1) { id } } query B { user(id: 2) { id } }";
    let body = json!({"query": query, "operationName": "B"}).to_string();
    let (status, found) = send(&app, Method::POST, "/graphql", &body).await;
    assert_eq!((status, found), (StatusCode::OK, json!({"data": {"user": {"id": "2"}}})));
    let body = json!({"query": query, "operationName": "C"}).to_string();
    let (status, refused) = send(&app, Method::POST, "/graphql", &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["errors"][0]["message"], "Unknown operation named \"C\".");
}

#[tokio::test]
async fn a_request_that_is_not_a_graphql_request_is_400() {
    let app = router();
    for body in ["not json", "[]", "{}", r#"{"query": 1}"#, r#"{"query": "{ users { id } }", "variables": []}"#] {
        let (status, refused) = send(&app, Method::POST, "/graphql", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(refused["errors"][0]["extensions"]["code"], "BAD_REQUEST", "{body}");
    }
    let body = r#"{"query": "{ users { id } }", "operationName": 3}"#;
    assert_eq!(send(&app, Method::POST, "/graphql", body).await.0, StatusCode::BAD_REQUEST);
    let null_parts = r#"{"query": "{ users { id } }", "variables": null, "operationName": null}"#;
    assert_eq!(send(&app, Method::POST, "/graphql", null_parts).await.0, StatusCode::OK);
}

#[tokio::test]
async fn graphql_takes_a_post_only() {
    let status = send(&router(), Method::GET, "/graphql?query={users{id}}", "").await.0;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn the_schema_is_served_as_text() {
    let request = Request::builder().uri("/graphql/schema.graphql").body(Body::empty()).unwrap();
    let response = router().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let kind = response.headers().get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok());
    assert_eq!(kind, Some("text/plain; charset=utf-8"));
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.as_ref(), SCHEMA.as_bytes());
}

#[test]
fn the_schema_names_what_the_endpoint_answers() {
    for (name, _) in USER_FIELDS.iter().filter(|(name, _)| !name.starts_with("__")) {
        assert!(SCHEMA.contains(&format!("  {name}: ")), "User.{name}");
    }
    for root in [
        "user(id: ID!): User",
        "users(limit: Int): [User!]!",
        "createUser(name: String, email: String!, role: String): User",
    ] {
        assert!(SCHEMA.contains(root), "{root}");
    }
}
