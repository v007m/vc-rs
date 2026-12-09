use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Request, StatusCode};
use serde_json::{Value, json};
use vc_executor::Redactor;
use vc_interfaces::{Transport, TransportError};
use vc_model::{HttpResponse, SourceFileId};
use vc_parser::Syntax;
use vc_testkit::{FakeTransport, RecordingTransport, Recordings, status};

use super::{Files, MASKED_NOTE, Place, Recorder, base, entries, relayed, shown, text};
use crate::error::EngineError;
use crate::mock_answer::Saved;
use crate::mock_fixture::Written;

fn response(body: &str, headers: &[(&str, &str)]) -> HttpResponse {
    let mut response = status(200);
    response.body = Bytes::from(body.to_owned());
    for (name, value) in headers {
        response
            .headers
            .append(http::HeaderName::from_bytes(name.as_bytes()).unwrap(), HeaderValue::from_str(value).unwrap());
    }
    response
}

/// Each file the recorder writes, as its path and text.
type Writes = Receiver<(String, String)>;

fn recorder(transport: Arc<dyn Transport>, redactor: Redactor) -> (Recorder, Writes) {
    let (sender, written) = mpsc::channel();
    let files = Files::spawn(Arc::new(Written(sender)), "https://api.example.com".to_owned(), HashMap::new());
    let recorder = Recorder::new("https://api.example.com/v1".to_owned(), (transport, Arc::new(redactor)), files);
    (recorder, written)
}

fn recording(answer: HttpResponse) -> (Recorder, Recordings) {
    let (transport, sent) = RecordingTransport::new(Arc::new(FakeTransport::scripted(vec![Ok(answer)])));
    (recorder(Arc::new(transport), Redactor::new(&[])).0, sent)
}

fn place(path: &str) -> Place {
    Place { file: "users".into(), api: "get".into(), method: "GET".into(), path: path.into() }
}

#[test]
fn the_target_is_an_http_or_https_url_without_a_query() {
    assert_eq!(base("https://api.example.com/v1/").unwrap(), "https://api.example.com/v1");
    assert_eq!(base("http://localhost:8080").unwrap(), "http://localhost:8080");
    for bad in ["ftp://x.io", "api.example.com", "https://x.io/?key=1", ""] {
        let Err(EngineError::Setting { origin, reason, .. }) = base(bad) else { panic!("{bad}") };
        assert_eq!(origin, "--record");
        assert!(reason.contains("is not an http or https URL"), "{reason}");
    }
}

#[test]
fn the_header_comment_names_the_url_without_its_userinfo_or_query() {
    assert_eq!(shown("https://ada:pw@api.example.com:8443/v1/?key=1"), "https://api.example.com:8443/v1");
    assert_eq!(shown("http://localhost"), "http://localhost");
}

#[tokio::test]
async fn a_request_goes_on_with_its_method_body_and_headers_but_not_host_or_hop_by_hop_ones() {
    let (recorder, sent) = recording(response("{}", &[]));
    let request = Request::post("/users?dryRun=1")
        .header("host", "127.0.0.1:7422")
        .header("connection", "keep-alive")
        .header("authorization", "Bearer abc")
        .header("x-trace", "t-1")
        .body(Bytes::from_static(b"{\"name\":\"Ada\"}"))
        .unwrap();
    let answered = recorder.forward(&request).await.unwrap();
    assert_eq!(answered.status, StatusCode::OK);
    let sent = sent.take().pop().unwrap().request;
    assert_eq!(sent.method, http::Method::POST);
    assert_eq!(sent.uri.to_string(), "https://api.example.com/v1/users?dryRun=1");
    assert_eq!(sent.body, Bytes::from_static(b"{\"name\":\"Ada\"}"));
    assert!(!sent.headers.contains_key("host") && !sent.headers.contains_key("connection"));
    assert_eq!(sent.headers["authorization"], "Bearer abc");
    assert_eq!(sent.headers["x-trace"], "t-1");
}

#[tokio::test]
async fn a_target_that_cannot_be_reached_is_a_502_under_v5138() {
    let refused = TransportError::Connect { host: "api.example.com".into(), reason: "connection refused".into() };
    let (recorder, _) = recorder(Arc::new(FakeTransport::scripted(vec![Err(refused)])), Redactor::new(&[]));
    let forwarded = recorder.forward(&Request::get("/users").body(Bytes::new()).unwrap()).await;
    let Err(reply) = forwarded else { panic!("{forwarded:?}") };
    assert_eq!(reply.status(), 502);
    let body: Value = serde_json::from_slice(reply.body()).unwrap();
    assert_eq!(body["code"], "V5138");
    assert!(body["message"].as_str().unwrap().contains("connection refused"));
}

#[tokio::test]
async fn a_saved_response_leaves_out_masked_and_never_saved_headers_and_replaces_the_same_entry() {
    let (recorder, written) = recorder(Arc::new(FakeTransport::echo()), Redactor::new(&["x-api-key".to_owned()]));
    let headers = [
        ("content-type", "application/json"),
        ("set-cookie", "s=1"),
        ("x-api-key", "k-123456"),
        ("date", "Tue, 08 Dec 2026 10:00:00 GMT"),
        ("content-length", "9"),
        ("x-request-id", "r-1"),
    ];
    recorder.keep(place("/users/1"), &response(r#"{"id":1}"#, &headers)).await.unwrap();
    let (path, first) = written.recv().unwrap();
    assert_eq!(path, "mocks/users.yaml");
    assert_eq!(
        first,
        "# Recorded by `vc mock --record` from https://api.example.com\nresponses:\n  - api: get\n    method: GET\n    \
         path: /users/1\n    status: 200\n    headers:\n      content-type: application/json\n      x-request-id: r-1\n    \
         body:\n      id: 1\n"
    );
    recorder.keep(place("/users/1"), &response(r#"{"id":2}"#, &[])).await.unwrap();
    recorder.keep(place("/users/2"), &response("plain text", &[])).await.unwrap();
    let last = written.try_iter().last().unwrap().1;
    assert_eq!(last.matches("- api: get").count(), 2, "{last}");
    assert!(last.contains("id: 2") && !last.contains("id: 1") && last.contains("body: plain text"), "{last}");
}

#[tokio::test]
async fn a_response_holding_a_masked_value_or_bytes_that_are_not_text_is_not_saved() {
    let redactor = Redactor::new(&[]);
    redactor.hide_fields(["password"]);
    redactor.hide_values(["s3cr3t-token"]);
    let (recorder, written) = recorder(Arc::new(FakeTransport::echo()), redactor);
    let field = recorder.keep(place("/a"), &response(r#"{"password":"x"}"#, &[])).await;
    assert_eq!(field, Err(MASKED_NOTE.to_owned()));
    let value = recorder.keep(place("/b"), &response("token s3cr3t-token", &[])).await;
    assert_eq!(value, Err(MASKED_NOTE.to_owned()));
    let header = recorder.keep(place("/c"), &response("{}", &[("x-echo", "s3cr3t-token")])).await;
    assert_eq!(header, Err(MASKED_NOTE.to_owned()));
    let mut binary = status(200);
    binary.body = Bytes::from_static(&[0xff, 0xfe, 0x00]);
    assert_eq!(recorder.keep(place("/d"), &binary).await, Err("not saved: the body is not UTF-8".to_owned()));
    assert!(written.try_recv().is_err());
}

#[test]
fn a_written_file_reads_back_as_the_same_entries() {
    let saved = vec![
        Saved {
            api: "get".into(),
            method: "GET".into(),
            path: "/users/1?full=true".into(),
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: json!({"id": 1, "tags": ["a", "b: c"], "note": "line\nbreak", "none": null}),
        },
        Saved {
            api: "remove".into(),
            method: "DELETE".into(),
            path: "/users/1".into(),
            status: 204,
            ..Saved::default()
        },
    ];
    let written = text("https://api.example.com", &saved);
    let (node, diagnostics) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, &written);
    assert!(!diagnostics.has_errors(), "{written}");
    assert_eq!(entries(&vc_compiler::to_json(&node.unwrap())), saved);
}

#[test]
fn an_entry_without_its_keys_or_with_a_bad_status_is_left_out() {
    let doc = json!({"responses": [
        {"api": "get", "method": "GET", "path": "/a", "status": 200},
        {"api": "get", "method": "GET", "status": 200},
        {"api": "get", "method": "GET", "path": "/b", "status": 99},
        {"api": "get", "method": "GET", "path": "/c", "status": "ok"}
    ]});
    assert_eq!(entries(&doc).len(), 1);
    assert_eq!(entries(&json!({"other": 1})), []);
}

#[test]
fn a_relayed_response_drops_the_length_and_encoding_of_the_body_it_decoded() {
    let mut answered = response("hello", &[("content-encoding", "gzip"), ("content-length", "25"), ("x-a", "1")]);
    answered.status = StatusCode::CREATED;
    let relayed = relayed(answered);
    assert_eq!(relayed.status(), 201);
    assert_eq!(relayed.body(), &Bytes::from_static(b"hello"));
    let expected: HeaderMap =
        std::iter::once((http::header::HeaderName::from_static("x-a"), HeaderValue::from_static("1"))).collect();
    assert_eq!(relayed.headers(), &expected);
}
