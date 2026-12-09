use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use bytes::Bytes;
use http::Request;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use vc_executor::Redactor;
use vc_interfaces::RequestHandler;
use vc_model::HttpResponse;
use vc_testkit::{FakeTransport, ScriptedRandom, status};

use super::{Handler, respond};
use crate::mock::MockHit;
use crate::mock_answer::{Answer, Answers, How};
use crate::mock_check::Rules;
use crate::mock_faults::{Draws, Faults};
use crate::mock_fixture::{Written, program};
use crate::mock_record::{Files, Recorder};
use crate::mock_routes::{Route, Routes};
use crate::mock_store::{Plan, Store};

const USERS: &str = r"baseUrl: ${var.baseUrl}
vars: {userId: 1}
apis:
  - id: list
    path: /users
  - id: create
    method: POST
    path: /users
    body: {name: Ada}
    expect:
      status: 201
    save:
      userId: ${response.body.id}
  - id: get
    path: /users/${var.userId}
  - id: remove
    method: DELETE
    path: /users/${var.userId}
  - id: health
    path: /health
    expect:
      body:
        match:
          ok: true
";

/// How a test's handler is set up.
#[derive(Default)]
struct Setup {
    validate: bool,
    stateless: bool,
    faults: Faults,
    recorder: Option<Recorder>,
}

fn handler(setup: Setup) -> (Handler, UnboundedReceiver<MockHit>) {
    let program = program(USERS, &[]);
    let answers =
        Answers { program: program.clone(), snapshots: HashMap::new(), saved: HashMap::new(), seed: 7, started_ms: 0 };
    let routes = Routes::new(program.apis.values().map(Route::of).collect());
    let rules = program.apis.values().filter(|_| setup.validate).map(|api| (api.id, Rules::of(&answers, api)));
    let rules = rules.collect();
    let plan = Plan::new(&program, &routes);
    let store =
        (!setup.stateless).then(|| (Store::spawn(plan.id_fields.clone(), Arc::new(ScriptedRandom::seeded(3))), plan));
    let (log, hits) = unbounded_channel();
    let draws = Draws(Arc::new(ScriptedRandom::seeded(5)));
    let handler = Handler { answers, routes, rules, faults: setup.faults, draws, store, recorder: setup.recorder, log };
    (handler, hits)
}

fn request(method: &str, target: &str, body: Option<&Value>) -> Request<Bytes> {
    let body = body.map_or_else(Bytes::new, |body| Bytes::from(body.to_string()));
    Request::builder().method(method).uri(target).body(body).unwrap()
}

/// The status and body (JSON, text, or null when empty) `handler` answers `request` with.
async fn ask(handler: &Handler, request: Request<Bytes>) -> (u16, Value) {
    let response = handler.handle(request).await;
    let body = response.body();
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(body).into_owned()))
    };
    (response.status().as_u16(), value)
}

fn hit(hits: &mut UnboundedReceiver<MockHit>) -> (Option<String>, Option<String>) {
    let hit = hits.try_recv().unwrap();
    (hit.api, hit.note)
}

fn named(api: &str, note: &str) -> (Option<String>, Option<String>) {
    (Some(api.to_owned()), Some(note.to_owned()))
}

#[tokio::test]
async fn a_request_no_route_matches_is_a_404_naming_its_method_and_path_and_is_logged() {
    let (handler, mut hits) = handler(Setup::default());
    let (code, body) = ask(&handler, request("PUT", "/health?x=1", None)).await;
    assert_eq!((code, body["code"].as_str(), body["path"].as_str()), (404, Some("notFound"), Some("/health")));
    let logged = hits.try_recv().unwrap();
    assert_eq!((logged.method.as_str(), logged.path.as_str(), logged.status), ("PUT", "/health?x=1", 404));
    assert_eq!((logged.api, logged.note), (None, None));
}

#[tokio::test]
async fn a_request_that_does_not_fit_its_api_is_refused_unless_validation_is_off() {
    let (checked, mut hits) = handler(Setup { validate: true, ..Setup::default() });
    let (code, body) = ask(&checked, request("POST", "/users", Some(&json!({"other": 1})))).await;
    assert_eq!((code, body["code"].as_str()), (400, Some("V5137")));
    assert_eq!(body["problems"], json!([{"path": "body.name", "reason": "is required and missing"}]));
    assert_eq!(hit(&mut hits), named("users#create", "V5137"));
    let (code, _) = ask(&checked, request("POST", "/users", None)).await;
    assert_eq!(code, 400);
    let (unchecked, _) = handler(Setup::default());
    assert_eq!(ask(&unchecked, request("POST", "/users", Some(&json!({"other": 1})))).await.0, 201);
}

#[tokio::test]
async fn a_created_item_is_read_listed_and_removed_through_the_store() {
    let (handler, mut hits) = handler(Setup { validate: true, ..Setup::default() });
    let (code, made) = ask(&handler, request("POST", "/users", Some(&json!({"name": "Ada"})))).await;
    assert_eq!((code, made["name"].as_str()), (201, Some("Ada")));
    assert_eq!(hit(&mut hits), named("users#create", "crud"));
    let id = match &made["id"] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let item = format!("/users/{id}");
    assert_eq!(ask(&handler, request("GET", &item, None)).await, (200, made.clone()));
    assert_eq!(ask(&handler, request("GET", "/users?limit=5", None)).await, (200, json!([made])));
    assert_eq!(ask(&handler, request("DELETE", &item, None)).await, (200, Value::Null));
    let (code, body) = ask(&handler, request("GET", &item, None)).await;
    assert_eq!((code, body["message"].as_str()), (404, Some(format!("vc mock: no item `{id}`").as_str())));
    let notes: Vec<_> = std::iter::from_fn(|| hits.try_recv().ok()).map(|hit| hit.note).collect();
    assert_eq!(notes, vec![Some("crud".to_owned()); 4]);
}

#[tokio::test]
async fn a_stateless_mock_answers_each_api_on_its_own() {
    let (handler, mut hits) = handler(Setup { stateless: true, ..Setup::default() });
    ask(&handler, request("POST", "/users", Some(&json!({"name": "Ada"})))).await;
    assert_eq!(hit(&mut hits), named("users#create", "generated"));
    let (code, _) = ask(&handler, request("GET", "/users/never-made", None)).await;
    assert_eq!(code, 200);
    assert_eq!(hit(&mut hits), named("users#get", "generated"));
}

#[tokio::test]
async fn an_api_outside_a_resource_gets_its_generated_answer() {
    let (handler, mut hits) = handler(Setup::default());
    assert_eq!(ask(&handler, request("GET", "/health", None)).await, (200, json!({"ok": true})));
    assert_eq!(hit(&mut hits), named("users#health", "generated"));
}

#[tokio::test]
async fn an_error_rate_of_100_percent_faults_every_request_with_the_status_asked_for() {
    let faults = Faults::new(None, Some("100%"), Some(503)).unwrap();
    let (handler, mut hits) = handler(Setup { faults, ..Setup::default() });
    let (code, body) = ask(&handler, request("GET", "/health", None)).await;
    assert_eq!((code, body["code"].as_str()), (503, Some("fault")));
    assert_eq!(hit(&mut hits), (None, Some("fault".to_owned())));
}

#[tokio::test(start_paused = true)]
async fn a_delay_holds_the_answer_back() {
    let faults = Faults::new(Some("250ms"), None, None).unwrap();
    let (handler, _) = handler(Setup { faults, ..Setup::default() });
    let started = tokio::time::Instant::now();
    assert_eq!(ask(&handler, request("GET", "/health", None)).await.0, 200);
    assert!(started.elapsed() >= Duration::from_millis(250));
}

fn answered(body: &str) -> HttpResponse {
    let mut response = status(200);
    response.body = Bytes::from(body.to_owned());
    response
}

#[tokio::test]
async fn record_mode_relays_every_answer_and_saves_those_an_api_matches() {
    let transport = FakeTransport::scripted(vec![Ok(answered(r#"{"id":1}"#)), Ok(answered("elsewhere"))]);
    let (sender, written) = mpsc::channel();
    let files = Files::spawn(Arc::new(Written(sender)), "https://api.example.com".to_owned(), HashMap::new());
    let ports = (Arc::new(transport) as _, Arc::new(Redactor::new(&[])));
    let recorder = Recorder::new("https://api.example.com".to_owned(), ports, files);
    let (handler, mut hits) = handler(Setup { validate: true, recorder: Some(recorder), ..Setup::default() });
    assert_eq!(ask(&handler, request("GET", "/users/1", None)).await, (200, json!({"id": 1})));
    assert_eq!(hit(&mut hits), named("users#get", "recorded"));
    let (path, text) = written.try_recv().unwrap();
    assert_eq!(path, "mocks/users.yaml");
    assert!(text.contains("  - api: get\n    method: GET\n    path: /users/1\n    status: 200\n"), "{text}");
    assert_eq!(ask(&handler, request("GET", "/other", None)).await, (200, json!("elsewhere")));
    assert_eq!(hit(&mut hits), (None, Some("recorded; not saved: no api matches".to_owned())));
    assert!(written.try_recv().is_err());
}

fn answer(status: u16, body: Option<Value>, headers: &[(&str, &str)]) -> Answer {
    let headers = headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    Answer { status, body, headers, how: How::Saved }
}

#[test]
fn a_saved_answer_keeps_its_headers_and_text_but_never_its_length_or_transfer_headers() {
    let saved = [
        ("content-type", "text/plain"),
        ("content-length", "99"),
        ("Content-Encoding", "gzip"),
        ("transfer-encoding", "chunked"),
        ("connection", "close"),
    ];
    let text = respond(&answer(200, Some(json!("hi")), &saved));
    assert_eq!(text.body(), &Bytes::from_static(b"hi"));
    assert_eq!(text.headers()["content-type"], "text/plain");
    for dropped in ["content-length", "content-encoding", "transfer-encoding", "connection"] {
        assert!(!text.headers().contains_key(dropped), "{dropped}");
    }
    let quoted = respond(&answer(200, Some(json!("hi")), &[]));
    assert_eq!(quoted.body(), &Bytes::from_static(b"\"hi\""));
    for (code, body) in [(204, Some(json!({"a": 1}))), (304, Some(json!(1))), (200, None), (200, Some(Value::Null))] {
        assert!(respond(&answer(code, body, &[])).body().is_empty(), "{code}");
    }
}
