use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use vc_model::Program;

use super::{Answer, Answers, Asked, How, Saved, status};
use crate::mock_fixture::{api, program};

const USERS: &str = r"baseUrl: ${var.baseUrl}
vars: {userId: 1}
apis:
  - id: get
    path: /users/${var.userId}
    operationId: getUser
  - id: create
    method: POST
    path: /users
    expect:
      status: 201
      body:
        match:
          name: {$type: string}
          role: user
    save:
      userId: ${response.body.id}
      token: ${response.body.auth.token}
      name: ${response.body.name}
  - id: accepted
    method: PUT
    path: /jobs
    expect:
      status: [2xx, 404]
  - id: empty
    method: DELETE
    path: /users/${var.userId}
  - id: listed
    path: /users
    operationId: listUsers
";

fn answers(program: Arc<Program>, saved: Vec<Saved>) -> Answers {
    let snapshot = json!({"paths": {
        "/users/{id}": {"get": {"operationId": "getUser", "responses": {"200": {"content": {"application/json": {
            "example": {"id": "u-1", "from": "example"}
        }}}}}},
        "/users": {"get": {"operationId": "listUsers", "responses": {"200": {"content": {"application/json": {
            "schema": {"type": "array", "items": {"$ref": "#/components/schemas/User"}, "minItems": 2, "maxItems": 2}
        }}}}}}
    }, "components": {"schemas": {"User": {"type": "object", "properties": {"id": {"const": 9}}}}}});
    Answers {
        program,
        snapshots: HashMap::from([("users".to_owned(), snapshot)]),
        saved: HashMap::from([("users".to_owned(), saved)]),
        seed: 42,
        started_ms: 0,
    }
}

fn saved(api: &str, path: &str, body: Value) -> Saved {
    Saved { api: api.into(), method: "POST".into(), path: path.into(), status: 202, headers: vec![], body }
}

fn ask(answers: &Answers, id: &str, target: &str, body: Option<&Value>) -> Answer {
    answers.answer(&Asked { api: api(&answers.program, id), target, body })
}

#[test]
fn the_snapshot_example_comes_first() {
    let answers = answers(program(USERS, &[]), vec![]);
    let answer = ask(&answers, "users#get", "/users/1", None);
    assert_eq!((answer.how, answer.status), (How::Example, 200));
    assert_eq!(answer.body, Some(json!({"id": "u-1", "from": "example"})));
    assert_eq!(answers.how(api(&answers.program, "users#get")), How::Example);
}

#[test]
fn a_saved_entry_for_the_same_path_wins_over_the_apis_first_with_its_own_status() {
    let entries =
        vec![saved("create", "/users?a=1", json!({"n": 1})), saved("users#create", "/users", json!({"n": 2}))];
    let answers = answers(program(USERS, &[]), entries);
    let exact = ask(&answers, "users#create", "/users", None);
    assert_eq!((exact.how, exact.status, exact.body), (How::Saved, 202, Some(json!({"n": 2}))));
    let first = ask(&answers, "users#create", "/users?b=2", None);
    assert_eq!(first.body, Some(json!({"n": 1})));
    assert_eq!(answers.how(api(&answers.program, "users#create")), How::Saved);
}

#[test]
fn a_generated_body_follows_the_expect_fills_the_saves_and_takes_the_request() {
    let answers = answers(program(USERS, &[]), vec![]);
    let sent = json!({"name": "Ada", "extra": true});
    let answer = ask(&answers, "users#create", "/users", Some(&sent));
    assert_eq!((answer.how, answer.status), (How::Generated, 201));
    let body = answer.body.unwrap();
    assert_eq!(body["name"], "Ada");
    assert_eq!(body["extra"], true);
    assert_eq!(body["role"], "user");
    assert!(!body["id"].is_null());
    assert!(body["auth"]["token"].is_string());
}

#[test]
fn the_same_request_gets_the_same_generated_body_and_another_path_may_not() {
    let answers = answers(program(USERS, &[]), vec![]);
    let once = ask(&answers, "users#create", "/users", None).body;
    assert_eq!(ask(&answers, "users#create", "/users", None).body, once);
}

#[test]
fn a_snapshot_schema_is_sampled_with_its_refs() {
    let answers = answers(program(USERS, &[]), vec![]);
    let answer = ask(&answers, "users#listed", "/users", None);
    assert_eq!(answer.how, How::Generated);
    assert_eq!(answer.body, Some(json!([{"id": 9}, {"id": 9}])));
}

#[test]
fn the_status_is_the_first_written_a_class_gives_its_first_code_and_none_gives_success() {
    let program = program(USERS, &[]);
    assert_eq!(status(api(&program, "users#accepted")), 200);
    assert_eq!(status(api(&program, "users#create")), 201);
    assert_eq!(status(api(&program, "users#empty")), 200);
}

#[test]
fn an_api_with_nothing_to_go_on_answers_no_body_and_a_put_body_becomes_the_answer() {
    let answers = answers(program(USERS, &[]), vec![]);
    assert_eq!(ask(&answers, "users#empty", "/users/1", None).body, None);
    let sent = json!({"state": "done"});
    assert_eq!(ask(&answers, "users#accepted", "/jobs", Some(&sent)).body, Some(sent.clone()));
    assert_eq!(ask(&answers, "users#get", "/users/1", Some(&sent)).body.unwrap()["from"], "example");
}
