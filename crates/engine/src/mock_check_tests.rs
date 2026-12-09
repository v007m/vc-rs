use std::collections::HashMap;

use http::{HeaderMap, HeaderValue};
use serde_json::{Value, json};

use super::{Body, Rules, Sent};
use crate::mock_answer::Answers;
use crate::mock_fixture::{api, program};

const USERS: &str = r#"baseUrl: ${var.baseUrl}
apis:
  - id: create
    method: POST
    path: /users
    query: {dryRun: "false"}
    body: {name: Ada, email: ada@example.com}
  - id: specced
    method: POST
    path: /orders
    operationId: createOrder
  - id: strict
    method: PUT
    path: /orders
    operationId: replaceOrder
  - id: plain
    path: /health
"#;

fn answers() -> Answers {
    let snapshot = json!({"paths": {"/orders": {
        "parameters": [{"in": "header", "name": "X-Tenant", "required": true}],
        "post": {
            "operationId": "createOrder",
            "parameters": [{"in": "query", "name": "region", "required": true}],
            "requestBody": {"content": {"application/json": {"schema": {
                "type": "object",
                "required": ["sku"],
                "properties": {"sku": {"type": "string"}, "count": {"type": "integer"}}
            }}}},
            "responses": {"201": {"description": "made"}}
        },
        "put": {
            "operationId": "replaceOrder",
            "requestBody": {"required": true, "content": {"application/json": {"schema": {"type": "object"}}}},
            "responses": {"200": {"description": "replaced"}}
        }
    }}});
    Answers {
        program: program(USERS, &[]),
        snapshots: HashMap::from([("users".to_owned(), snapshot)]),
        saved: HashMap::new(),
        seed: 1,
        started_ms: 0,
    }
}

fn problems(id: &str, body: Body<'_>, query: &[&str], headers: &[&str]) -> Vec<(String, String)> {
    let answers = answers();
    let rules = Rules::of(&answers, api(&answers.program, id));
    let query: Vec<String> = query.iter().map(|name| (*name).to_owned()).collect();
    let mut map = HeaderMap::new();
    for name in headers {
        map.insert(http::HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_static("1"));
    }
    rules.problems(&Sent { body, query: &query, headers: &map })
}

fn paths(found: &[(String, String)]) -> Vec<&str> {
    found.iter().map(|(path, _)| path.as_str()).collect()
}

#[test]
fn without_a_snapshot_the_apis_body_keys_and_query_keys_are_required() {
    let sent = json!({"name": "Bo", "email": "b@x.io", "more": 1});
    assert_eq!(problems("users#create", Body::Json(&sent), &["dryRun"], &[]), []);
    let partial = json!({"name": "Bo"});
    let found = problems("users#create", Body::Json(&partial), &[], &[]);
    assert_eq!(paths(&found), ["body.email", "query.dryRun"]);
    assert_eq!(found[0].1, "is required and missing");
}

#[test]
fn a_body_that_is_missing_or_not_json_does_not_fit_an_api_with_a_json_body() {
    assert_eq!(paths(&problems("users#create", Body::Empty, &["dryRun"], &[])), ["body"]);
    let found = problems("users#create", Body::Other, &["dryRun"], &[]);
    assert_eq!(found, [("body".to_owned(), "is not JSON".to_owned())]);
}

#[test]
fn with_a_snapshot_the_request_schema_and_required_parameters_are_checked() {
    let good = json!({"sku": "a-1", "count": 2});
    assert_eq!(problems("users#specced", Body::Json(&good), &["region"], &["x-tenant"]), []);
    let bad = json!({"count": "two"});
    let found = problems("users#specced", Body::Json(&bad), &[], &[]);
    assert!(paths(&found).contains(&"body"), "{found:?}");
    assert!(paths(&found).contains(&"body/count"), "{found:?}");
    assert!(paths(&found).contains(&"query.region"));
    assert!(paths(&found).contains(&"headers.X-Tenant"));
}

#[test]
fn an_empty_body_fits_unless_the_snapshot_says_the_body_is_required() {
    assert_eq!(problems("users#specced", Body::Empty, &["region"], &["x-tenant"]), []);
    let found = problems("users#strict", Body::Empty, &[], &["x-tenant"]);
    assert_eq!(found, [("body".to_owned(), "is required and missing".to_owned())]);
    let not_json = problems("users#specced", Body::Other, &["region"], &["x-tenant"]);
    assert_eq!(not_json, [("body".to_owned(), "is not JSON".to_owned())]);
}

#[test]
fn a_problem_never_echoes_the_value_sent() {
    let bad = json!({"sku": 12_345_678, "count": "secret-value"});
    let found = problems("users#specced", Body::Json(&bad), &["region"], &["x-tenant"]);
    assert_ne!(found, []);
    assert!(found.iter().all(|(_, reason)| !reason.contains("secret-value") && !reason.contains("12345678")));
}

#[test]
fn an_api_with_no_body_or_query_takes_anything() {
    assert_eq!(problems("users#plain", Body::Other, &[], &[]), []);
    assert_eq!(problems("users#plain", Body::Json(&Value::Null), &[], &[]), []);
}
