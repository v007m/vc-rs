use std::sync::Arc;

use http::HeaderValue;
use serde_json::{Value, json};
use vc_executor::MASKED;
use vc_interfaces::TransportError;
use vc_model::{CheckKind, HttpResponse, RenderedRequest};
use vc_testkit::{FakeTransport, FakeVcs, MemorySources, status};

use crate::sample::builder;
use crate::{CallReport, CallRequest, Engine};

/// The session token the login answers with: test data, in no real provider's key format.
const TOKEN: &str = "sess-fixture-91d4";

const CONFIG: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nredact:\n  fields: [token]\n  headers: [session]\n",
);
const AUTH: (&str, &[u8]) = (
    "services/auth/auth.api.yaml",
    b"baseUrl: ${var.baseUrl}\napis:\n  - id: login\n    method: POST\n    path: /login\n    body: {user: ada}\n    expect: {status: 201, body: {match: {id: 7}}}\n    save:\n      userId: ${response.body.id}\n      sessionToken: ${response.body.token}\n      sessionHeader: ${response.headers.session}\n  - id: down\n    path: /down\n",
);

/// `/login` answers 201 with an id and the session token, in the body and a header; `/down` cannot be reached.
fn answer(request: &RenderedRequest, _: usize) -> Result<HttpResponse, TransportError> {
    if request.uri.path() == "/down" {
        return Err(TransportError::Connect { host: "x:80".into(), reason: "refused".into() });
    }
    let mut response = status(201);
    response.headers.insert("session", HeaderValue::from_static(TOKEN));
    response.body = format!(r#"{{"id": 7, "token": "{TOKEN}"}}"#).into();
    Ok(response)
}

fn project() -> Engine {
    builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[CONFIG, AUTH])))
        .transport(Arc::new(FakeTransport::new(answer)))
        .build()
        .unwrap()
}

async fn call(api: &str) -> CallReport {
    project().call(&CallRequest { api: api.into(), ..CallRequest::default() }).await.unwrap()
}

#[tokio::test]
async fn a_call_reports_its_exchange_and_checks_masked() {
    let report = call("auth#login").await;
    let exchange = report.exchange.unwrap();
    assert_eq!((exchange.request.method.as_str(), exchange.response.status.as_u16()), ("POST", 201));
    assert_eq!(exchange.request.body.as_ref(), br#"{"user":"ada"}"#);
    let body: Value = serde_json::from_slice(&exchange.response.body).unwrap();
    assert_eq!(body, json!({"id": 7, "token": MASKED}));
    let kinds: Vec<(CheckKind, bool)> = report.checks.iter().map(|check| (check.kind, check.passed)).collect();
    assert_eq!(kinds.len(), 2, "{kinds:?}");
    assert!(kinds.iter().all(|(_, passed)| *passed), "{kinds:?}");
    assert_eq!(kinds[0].0, CheckKind::Status);
}

#[tokio::test]
async fn a_saved_value_names_its_source_and_one_read_from_a_masked_field_is_masked_whole() {
    let report = call("auth#login").await;
    let saved = |name: &str| report.saved.iter().find(|saved| saved.name == name).cloned().unwrap();
    let id = saved("userId");
    assert_eq!((id.from.as_str(), id.value), ("${response.body.id}", json!(7)));
    let token = saved("sessionToken");
    assert_eq!((token.from.as_str(), token.value), ("${response.body.token}", json!(MASKED)));
    let header = saved("sessionHeader");
    assert_eq!((header.from.as_str(), header.value), ("${response.headers.session}", json!(MASKED)));
    assert_eq!(report.response.as_ref().map(|response| response["headers"]["session"].clone()), Some(json!(MASKED)));
    assert!(!format!("{report:?}").contains(TOKEN), "the token leaks: {report:?}");
}

#[tokio::test]
async fn a_call_that_got_no_response_has_no_exchange_and_says_why() {
    let report = call("auth#down").await;
    assert_eq!(report.exit, 1);
    assert!(report.exchange.is_none() && report.saved.is_empty());
    assert!(report.text.contains("cannot connect"), "{}", report.text);
}

const RULED: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nredact:\n  rules:\n    - regex: 'note-[0-9]+'\n    - cel: \"field.name == 'team'\"\n",
);
const NOTES: (&str, &[u8]) = (
    "services/notes/notes.api.yaml",
    b"baseUrl: ${var.baseUrl}\napis:\n  - id: get\n    path: /note\n    expect: {body: {match: {note: other}}}\n",
);

#[tokio::test]
async fn the_text_response_and_exchange_of_a_call_are_masked_by_the_redact_rules() {
    let engine = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[RULED, NOTES])))
        .transport(Arc::new(FakeTransport::new(|_, _| {
            let mut response = status(200);
            response.body = r#"{"note": "note-4417", "team": "kestrel"}"#.into();
            Ok(response)
        })))
        .build()
        .unwrap();
    let report = engine.call(&CallRequest { api: "notes#get".into(), ..CallRequest::default() }).await.unwrap();
    assert_eq!(report.exit, 1, "the check on the note failed");
    let shown = format!("{}{:?}{:?}{:?}", report.text, report.response, report.exchange, report.checks);
    assert!(report.text.contains(MASKED), "{}", report.text);
    for value in ["note-4417", "kestrel"] {
        assert!(!shown.contains(value), "{value} shows: {shown}");
    }
}

const SESSIONS: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nredact:\n  fields: [session]\n",
);
const SESSION_API: (&str, &[u8]) = (
    "services/auth/auth.api.yaml",
    b"baseUrl: ${var.baseUrl}\napis:\n  - id: login\n    path: /login\n    save:\n      sessionToken: ${response.body.session.token}\n      gone: ${response.body.gone}\n",
);

#[tokio::test]
async fn a_value_saved_from_inside_a_field_masked_whole_is_masked_and_a_null_one_is_kept() {
    let engine = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[SESSIONS, SESSION_API])))
        .transport(Arc::new(FakeTransport::new(|_, _| {
            let mut response = status(200);
            response.body = format!(r#"{{"session": {{"token": "{TOKEN}"}}, "gone": null}}"#).into();
            Ok(response)
        })))
        .build()
        .unwrap();
    let report = engine.call(&CallRequest { api: "auth#login".into(), ..CallRequest::default() }).await.unwrap();
    let saved: Vec<(&str, Value)> =
        report.saved.iter().map(|saved| (saved.name.as_str(), saved.value.clone())).collect();
    assert_eq!(saved, [("gone", Value::Null), ("sessionToken", json!(MASKED))]);
    assert!(!format!("{report:?}").contains(TOKEN), "the token leaks: {report:?}");
}

#[tokio::test]
async fn a_call_s_ai_only_its_format_plugin_could_read_is_kept_masked() {
    let redactor = vc_executor::Redactor::new(&[]);
    redactor.hide_values(["sk-live-5ecret"]);
    let answered = json!({"status": 200, "ai": {"text": "leaked sk-live-5ecret", "cost": 0.5}});
    let shown = super::response(&redactor, Some(json!({"status": 200, "ai": null})), Some(&answered)).await.unwrap();
    assert_eq!(shown["ai"], json!({"text": "leaked ••••", "cost": 0.5}), "re-viewing cannot read it again");
    let read = json!({"status": 200, "ai": {"text": "own"}});
    let kept = super::response(&redactor, Some(read), Some(&answered)).await.unwrap();
    assert_eq!(kept["ai"]["text"], json!("own"), "a built-in format's re-viewed answer stands");
    let unread = super::response(&redactor, Some(json!({"ai": null})), Some(&json!({"ai": null}))).await.unwrap();
    assert_eq!(unread["ai"], Value::Null);
}

/// The tenant a reflected api's `baseUrl` reads from a secret: test data.
const TENANT: &str = "tenant-q8z3";

const TENANT_CONFIG: (&str, &[u8]) =
    ("vibranium.config.yaml", b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n");
const ORDERS: (&str, &[u8]) = (
    "services/orders/orders.api.yaml",
    b"type: grpc\nbaseUrl: https://h/${secret.TENANT}\ngrpc:\n  service: orders.v1.OrderService\n  reflection: true\napis:\n  - id: getOrder\n    grpc: {rpc: GetOrder}\n    body: {orderId: o-1}\n",
);

/// `bytes` as one gRPC message frame.
fn framed(bytes: &[u8]) -> Vec<u8> {
    let mut frame = vec![0];
    frame.extend(u32::try_from(bytes.len()).unwrap().to_be_bytes());
    frame.extend(bytes);
    frame
}

/// A reflection answer holding the mock's `.proto` (a `FileDescriptorResponse` is laid out as a
/// `FileDescriptorSet`), else the rpc's answer: the order `o-1`; each with OK trailers.
fn reflecting(request: &RenderedRequest) -> HttpResponse {
    let message = if request.uri.path().ends_with("/ServerReflectionInfo") {
        let text = include_str!("../../../bench/mock/proto/orders/v1/orders.proto");
        let texts = [("proto/orders/v1/orders.proto".to_owned(), text.to_owned())].into();
        let (_, set) =
            vc_compiler::proto_descriptors(texts, vec!["proto".to_owned()], "proto/orders/v1/orders.proto").unwrap();
        let mut reply = vec![0x22];
        let mut length = set.len();
        while length >= 0x80 {
            reply.push(u8::try_from(length & 0x7f).unwrap() | 0x80);
            length >>= 7;
        }
        reply.push(u8::try_from(length).unwrap());
        reply.extend(set);
        reply
    } else {
        vec![0x0a, 3, b'o', b'-', b'1']
    };
    let mut response = status(200);
    response.body = framed(&message).into();
    response.trailers.insert("grpc-status", HeaderValue::from_static("0"));
    response
}

#[tokio::test]
async fn a_reflected_call_whose_url_holds_a_secret_is_decoded_and_its_report_never_shows_the_secret() {
    let engine = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[TENANT_CONFIG, (".env.schema", b"TENANT=\n"), ORDERS])))
        .environment(Arc::new(vc_testkit::MemoryEnvironment::new(&[("TENANT", TENANT)])))
        .transport(Arc::new(FakeTransport::new(|request, _| Ok(reflecting(request)))))
        .build()
        .unwrap();
    let report = engine.call(&CallRequest { api: "orders#getOrder".into(), ..CallRequest::default() }).await.unwrap();
    assert_eq!(report.exit, 0, "{}", report.text);
    let body = report.response.as_ref().map(|response| response["body"].clone());
    assert_eq!(body, Some(json!({"id": "o-1", "state": "STATE_UNSPECIFIED", "totalCents": "0"})));
    let path = report.exchange.as_ref().map(|exchange| exchange.request.uri.path().to_owned());
    let masked_whole = "/%E2%80%A2%E2%80%A2%E2%80%A2%E2%80%A2/orders.v1.OrderService/GetOrder";
    assert_eq!(path.as_deref(), Some(masked_whole), "the exchange's URL is masked, the server read at the sent one");
    assert!(!format!("{report:?}").contains(TENANT), "the tenant leaks: {report:?}");
}

const MOVED: (&str, &[u8]) = (
    "services/orders/orders.api.yaml",
    b"type: grpc\nbaseUrl: https://h/${secret.TENANT}\ngrpc:\n  service: orders.v1.OrderService\n  reflection: true\nbeforeRequest:\n  - script: ../../hooks/move.ts#move\napis:\n  - id: getOrder\n    grpc: {rpc: GetOrder}\n    body: {orderId: o-1}\n    expect: {body: {match: {id: o-1}}}\n",
);
/// A `beforeRequest` hook that sends the call to the host `moved`.
const MOVE: (&str, &[u8]) = (
    "hooks/move.ts",
    b"export function move({ request }) { return { ...request, url: request.url.replace('//h/', '//moved/') }; }\n",
);

#[tokio::test]
async fn a_reflected_call_a_hook_moves_to_another_host_reports_the_body_its_checks_saw() {
    let engine = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[TENANT_CONFIG, (".env.schema", b"TENANT=\n"), MOVED, MOVE])))
        .environment(Arc::new(vc_testkit::MemoryEnvironment::new(&[("TENANT", TENANT)])))
        .transport(Arc::new(FakeTransport::new(|request, _| Ok(reflecting(request)))))
        .build()
        .unwrap();
    let report = engine.call(&CallRequest { api: "orders#getOrder".into(), ..CallRequest::default() }).await.unwrap();
    assert_eq!(report.exit, 0, "the checks saw the order decoded: {}", report.text);
    let host = report.exchange.as_ref().and_then(|exchange| exchange.request.uri.host().map(str::to_owned));
    assert_eq!(host.as_deref(), Some("moved"), "the hook moved the call");
    let body = report.response.as_ref().map(|response| response["body"].clone());
    assert_eq!(body, Some(json!({"id": "o-1", "state": "STATE_UNSPECIFIED", "totalCents": "0"})));
    assert!(!format!("{report:?}").contains(TENANT), "the tenant leaks: {report:?}");
}
