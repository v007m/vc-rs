use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::mpsc;

use bytes::Bytes;
use http::Request;
use serde_json::{Value, json};
use tokio::sync::mpsc::unbounded_channel;
use vc_interfaces::RequestHandler;
use vc_testkit::{FakeVcs, MemorySources};

use super::{MockRequest, MockRoute, MockServer};
use crate::Engine;
use crate::error::EngineError;
use crate::mock_fixture::{CONFIG, Written, engine};
use crate::sample::builder;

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
  - id: get
    path: /users/${var.userId}
  - id: me
    path: /users/${var.userId}
  - id: health
    path: /health
    operationId: health
";

const EVENTS: &str = r"type: sse
baseUrl: ${var.baseUrl}
apis:
  - id: feed
    path: /feed
";

const SNAPSHOT: &str = r"openapi: 3.0.3
info: {title: users, version: '1'}
paths:
  /health:
    get:
      operationId: health
      responses:
        '200':
          description: up
          content:
            application/json:
              example: {status: up}
";

const RECORDING: &str = r"responses:
  - api: list
    method: GET
    path: /users
    status: 200
    body:
      - {id: 7, name: Grace}
";

fn files() -> Vec<(&'static str, &'static [u8])> {
    vec![
        CONFIG,
        ("services/users/users.api.yaml", USERS.as_bytes()),
        ("services/events/events.api.yaml", EVENTS.as_bytes()),
        ("openapi/users.yaml", SNAPSHOT.as_bytes()),
        ("mocks/users.yaml", RECORDING.as_bytes()),
    ]
}

fn local() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}

fn asked(selectors: &[&str]) -> MockRequest {
    let selectors = selectors.iter().map(|selector| (*selector).to_owned()).collect();
    MockRequest { selectors, address: Some(local()), seed: Some(42), ..MockRequest::default() }
}

async fn mock(engine: &Engine, request: &MockRequest) -> Result<MockServer, EngineError> {
    engine.mock(request).await
}

/// The error `request` fails with; a mock that binds instead fails the test with its address.
async fn refused(engine: &Engine, request: &MockRequest) -> EngineError {
    match mock(engine, request).await {
        Ok(server) => panic!("bound {} instead of failing", server.address()),
        Err(error) => error,
    }
}

fn route(method: &str, path: &str, api: &str, answer: &str) -> MockRoute {
    MockRoute {
        method: method.to_owned(),
        path: path.to_owned(),
        api: api.to_owned(),
        answer: answer.to_owned(),
        crud: false,
        shadowed_by: None,
    }
}

async fn get(handler: &dyn RequestHandler, target: &str) -> (u16, Value) {
    let request = Request::get(target).body(Bytes::new()).unwrap();
    let response = handler.handle(request).await;
    (response.status().as_u16(), serde_json::from_slice(response.body()).unwrap_or(Value::Null))
}

#[tokio::test]
async fn lists_every_http_route_with_its_answer_and_skips_other_types() {
    let server = mock(&engine(&files()), &asked(&[])).await.unwrap();
    let crud = |mut route: MockRoute| {
        route.crud = true;
        route
    };
    let mut shadowed = route("GET", "/users/${var.userId}", "users#me", "generated");
    shadowed.shadowed_by = Some("users#get".to_owned());
    assert_eq!(
        server.routes(),
        [
            crud(route("GET", "/users", "users#list", "saved")),
            crud(route("POST", "/users", "users#create", "generated")),
            crud(route("GET", "/users/${var.userId}", "users#get", "generated")),
            shadowed,
            route("GET", "/health", "users#health", "example"),
        ]
    );
    assert_eq!(server.skipped(), ["events#feed (sse)"]);
    assert_eq!(server.hints(), ["baseUrl"]);
    assert_eq!((server.seed(), server.recording()), (42, None));
    assert_ne!(server.address().port(), 0);
}

#[tokio::test]
async fn answers_with_the_snapshot_example_and_the_recording() {
    let server = mock(&engine(&files()), &asked(&["users"])).await.unwrap();
    assert_eq!(get(&*server.handler, "/health").await, (200, json!({"status": "up"})));
    let stateless = MockRequest { stateless: true, ..asked(&["users#list"]) };
    let server = mock(&engine(&files()), &stateless).await.unwrap();
    assert_eq!(server.routes().len(), 1);
    assert_eq!(get(&*server.handler, "/users").await, (200, json!([{"id": 7, "name": "Grace"}])));
    assert_eq!(get(&*server.handler, "/health").await.0, 404);
}

#[tokio::test]
async fn validation_and_the_store_follow_the_request() {
    let free = MockRequest { no_validate: true, stateless: true, ..asked(&["users"]) };
    let server = mock(&engine(&files()), &free).await.unwrap();
    assert!(server.routes().iter().all(|route| !route.crud));
    let request = Request::post("/users").body(Bytes::from_static(b"{}")).unwrap();
    assert_eq!(server.handler.handle(request).await.status(), 201);
}

#[tokio::test]
async fn a_selector_that_names_nothing_or_only_other_types_is_refused() {
    let engine = engine(&files());
    let error = refused(&engine, &asked(&["nope"])).await;
    let EngineError::Selection { reason, .. } = &error else { panic!("{error:?}") };
    assert!(reason.contains("`nope`"), "{reason}");
    assert!(matches!(mock(&engine, &asked(&["users#nope"])).await, Err(EngineError::Selection { .. })));
    assert!(matches!(mock(&engine, &asked(&["events"])).await, Err(EngineError::NothingSelected { .. })));
}

#[tokio::test]
async fn a_project_with_errors_is_invalid() {
    let broken =
        [CONFIG, ("services/users/users.api.yaml", b"apis:\n  - id: a\n    path: /a\n    call: x\n".as_slice())];
    assert!(matches!(mock(&engine(&broken), &asked(&[])).await, Err(EngineError::Invalid(..))));
}

#[tokio::test]
async fn bad_fault_settings_and_a_taken_port_are_setting_errors() {
    let engine = engine(&files());
    let delay = MockRequest { delay: Some("soon".to_owned()), ..asked(&[]) };
    assert!(matches!(mock(&engine, &delay).await, Err(EngineError::Setting { .. })));
    let first = mock(&engine, &asked(&[])).await.unwrap();
    let taken = MockRequest { address: Some(first.address()), ..asked(&[]) };
    let error = refused(&engine, &taken).await;
    let EngineError::Setting { origin, reason, .. } = &error else { panic!("{error:?}") };
    assert_eq!(origin, "--port");
    assert!(reason.contains(&first.address().to_string()), "{reason}");
}

#[tokio::test]
async fn record_mode_needs_an_http_url_and_a_writer() {
    let record = |url: &str| MockRequest { record: Some(url.to_owned()), ..asked(&[]) };
    let mut unwritable = engine(&files());
    unwritable.writer = None;
    let error = refused(&unwritable, &record("ftp://x.io")).await;
    let EngineError::Setting { origin, .. } = &error else { panic!("{error:?}") };
    assert_eq!(origin, "--record");
    let error = refused(&unwritable, &record("https://api.example.com")).await;
    let EngineError::Setting { reason, .. } = &error else { panic!("{error:?}") };
    assert!(reason.contains("cannot write"), "{reason}");
    let (sender, _) = mpsc::channel();
    let writable = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&files())))
        .writer(Arc::new(Written(sender)))
        .build()
        .unwrap();
    let server = mock(&writable, &record("https://api.example.com")).await.unwrap();
    assert_eq!(server.recording(), Some("https://api.example.com"));
}

#[tokio::test]
async fn serves_until_stopped_and_relays_each_hit_to_the_log() {
    let server = mock(&engine(&files()), &asked(&["users"])).await.unwrap();
    let handler = Arc::clone(&server.handler);
    let (log, mut hits) = unbounded_channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let ended = tokio::spawn(server.serve(async move { drop(stopped.await) }, log));
    handler.handle(Request::get("/health").body(Bytes::new()).unwrap()).await;
    let hit = hits.recv().await.unwrap();
    assert_eq!((hit.path.as_str(), hit.status, hit.api.as_deref()), ("/health", 200, Some("users#health")));
    stop.send(()).unwrap();
    ended.await.unwrap().unwrap();
}
