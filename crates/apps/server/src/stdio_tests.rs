use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt as _, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio::task::JoinHandle;
use vc_contracts::engine::v1 as wire;
use vc_contracts::{read_frame, write_frame};

use super::{CONTRACT_VERSION, Events, SessionEnd, major, rpc_name, serve_stdio};
use crate::engine_fixture::{SECRET, project};
use crate::{ConnectError, ConnectService, Sink};

const EXTRA: &str = "services/users/extra.test.yaml";
const EXTRA_TEST: &str = "tests:\n  - id: getsExtra\n    call: users#list\n";

/// A client of a session over the fixture project, and everything the session wrote to it.
struct Client {
    to: WriteHalf<DuplexStream>,
    from: BufReader<ReadHalf<DuplexStream>>,
    session: JoinHandle<SessionEnd>,
    seen: Vec<Value>,
    _dir: tempfile::TempDir,
}

impl Client {
    fn start() -> Self {
        let (dir, api) = project();
        Self::serving(Arc::into_inner(api).unwrap().into_sdk_service(), dir)
    }

    /// A client of a session over `service`, which keeps `dir` until it goes.
    fn serving(service: ConnectService, dir: tempfile::TempDir) -> Self {
        let (client, server) = tokio::io::duplex(1 << 20);
        let (server_in, server_out) = tokio::io::split(server);
        let session = tokio::spawn(serve_stdio(service, (BufReader::new(server_in), server_out)));
        let (from, to) = tokio::io::split(client);
        Self { to, from: BufReader::new(from), session, seen: Vec::new(), _dir: dir }
    }

    /// A client whose session is initialized.
    async fn initialized() -> Self {
        let mut client = Self::start();
        let reply = client.request(1, "initialize", json!({"contractVersion": CONTRACT_VERSION})).await;
        assert!(reply.get("result").is_some(), "{reply}");
        client
    }

    async fn send(&mut self, message: &Value) {
        write_frame(&mut self.to, message).await.unwrap();
    }

    /// The session's next message.
    async fn next(&mut self) -> Value {
        let body = tokio::time::timeout(Duration::from_secs(20), read_frame(&mut self.from)).await;
        let message: Value = serde_json::from_slice(&body.unwrap().unwrap().unwrap()).unwrap();
        self.seen.push(message.clone());
        message
    }

    /// The answer to the request `method` with `params` and the id `id`.
    async fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).await;
        self.next().await
    }

    /// How the session ends once stdin does.
    async fn end(mut self) -> (SessionEnd, Vec<Value>) {
        self.to.shutdown().await.unwrap();
        drop(self.to);
        let end = tokio::time::timeout(Duration::from_secs(20), self.session).await.unwrap().unwrap();
        (end, self.seen)
    }
}

fn error_code(reply: &Value) -> i64 {
    reply["error"]["code"].as_i64().unwrap_or_else(|| panic!("an error: {reply}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn initialize_gives_the_versions_once() {
    let mut client = Client::start();
    let reply = client.request(1, "initialize", json!({"contractVersion": "1.4.2"})).await;
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"], json!({"contractVersion": CONTRACT_VERSION, "vcVersion": env!("CARGO_PKG_VERSION")}));
    let again = client.request(2, "initialize", json!({"contractVersion": "1.0.0"})).await;
    assert_eq!((error_code(&again), &again["id"]), (-32_600, &json!(2)));
    assert_eq!(client.end().await.0, SessionEnd::Closed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_another_major_version_is_refused_naming_both() {
    let mut client = Client::start();
    let reply = client.request(1, "initialize", json!({"contractVersion": "2.0.0"})).await;
    assert_eq!(error_code(&reply), -32_602);
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("1.0.0") && message.contains("2.0.0"), "{message}");
    let data = json!({"kind": "contractVersion", "server": CONTRACT_VERSION, "client": "2.0.0"});
    assert_eq!(reply["error"]["data"], data, "the refusal says it is the version's");
    let end = tokio::time::timeout(Duration::from_secs(20), client.session).await.unwrap().unwrap();
    assert_eq!(end, SessionEnd::Refused, "the session ends without waiting for stdin");
}

#[tokio::test(flavor = "multi_thread")]
async fn initialize_without_a_version_is_bad_params_and_the_session_waits_for_a_good_one() {
    let mut client = Client::start();
    for (id, params) in [(1, json!(null)), (2, json!({})), (3, json!({"contractVersion": "v1; rm -rf"}))] {
        let reply = client.request(id, "initialize", params).await;
        assert_eq!(error_code(&reply), -32_602, "{reply}");
        assert!(!reply.to_string().contains("rm -rf"), "a version not shaped like one is not echoed");
    }
    let reply = client.request(4, "initialize", json!({"contractVersion": "1"})).await;
    assert!(reply.get("result").is_some(), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_before_initialize_is_refused_and_the_session_goes_on() {
    let mut client = Client::start();
    let early = client.request(7, "engine/getProject", json!({})).await;
    assert_eq!((error_code(&early), &early["id"]), (-32_002, &json!(7)));
    let reply = client.request(8, "initialize", json!({"contractVersion": CONTRACT_VERSION})).await;
    assert!(reply.get("result").is_some(), "{reply}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_is_not_a_request_is_answered_and_the_session_goes_on() {
    let mut client = Client::initialized().await;
    let not_json = b"{not json";
    let frame = format!("Content-Length: {}\r\n\r\n", not_json.len());
    client.to.write_all(&[frame.as_bytes(), not_json].concat()).await.unwrap();
    let reply = client.next().await;
    assert_eq!((error_code(&reply), &reply["id"]), (-32_700, &Value::Null));
    for (message, id) in [
        (json!([1, 2]), Value::Null),
        (json!({"jsonrpc": "1.0", "id": 3, "method": "engine/getProject"}), json!(3)),
        (json!({"jsonrpc": "2.0", "id": {"x": 1}, "method": "engine/getProject"}), Value::Null),
        (json!({"jsonrpc": "2.0", "id": 4}), json!(4)),
    ] {
        client.send(&message).await;
        let reply = client.next().await;
        assert_eq!((error_code(&reply), &reply["id"]), (-32_600, &id), "{message}");
    }
    client.send(&json!({"jsonrpc": "2.0", "method": "engine/getProject"})).await;
    let reply = client.request(5, "engine/nope", json!({})).await;
    assert_eq!(reply["id"], 5, "a notification is not answered");
    assert_eq!(error_code(&reply), -32_601);
    assert!(reply["error"]["message"].as_str().unwrap().contains("engine/nope"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_method_is_named_back_only_when_it_is_shaped_like_one() {
    let mut client = Client::initialized().await;
    for (method, named) in
        [("engine/nope", true), ("other/compile", true), ("engine/Compile", true), ("engine/a b", false)]
    {
        let reply = client.request(2, method, json!({})).await;
        assert_eq!(error_code(&reply), -32_601, "{method}");
        assert_eq!(reply["error"]["message"].as_str().unwrap().contains(method), named, "{method}");
    }
    let long = format!("engine/{}", "a".repeat(100));
    let reply = client.request(3, &long, json!({})).await;
    assert!(!reply.to_string().contains(&long), "a long name is not echoed");
}

#[tokio::test(flavor = "multi_thread")]
async fn params_must_be_an_object_and_a_bad_request_message_is_an_engine_error() {
    let mut client = Client::initialized().await;
    let reply = client.request(2, "engine/compile", json!([1])).await;
    assert_eq!(error_code(&reply), -32_602);
    let reply = client.request(3, "engine/compile", json!({"overlay": 7})).await;
    assert_eq!((error_code(&reply), &reply["error"]["data"]["code"]), (-32_000, &json!("invalid_argument")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bad_overlay_gives_diagnostics_and_a_good_one_runs_and_exports_by_handle() {
    let mut client = Client::initialized().await;
    let bad = json!({"overlay": {EXTRA: "tests:\n  - id: getsExtra\n    call: users#nope\n"}});
    let reply = client.request(2, "engine/compile", bad).await;
    assert_eq!(reply["result"].get("program"), None, "{reply}");
    assert!(!reply["result"]["diagnostics"].as_array().unwrap().is_empty(), "{reply}");
    let reply = client.request(3, "engine/compile", json!({"overlay": {EXTRA: EXTRA_TEST}})).await;
    let program = reply["result"]["program"].as_str().unwrap().to_owned();
    client.send(&json!({"jsonrpc": "2.0", "id": "run-1", "method": "engine/run", "params": {"program": program, "handle": "h1"}})).await;
    let mut events = Vec::new();
    let result = loop {
        let message = client.next().await;
        if message.get("id").is_some() {
            break message;
        }
        events.push(message);
    };
    assert_eq!(result, json!({"jsonrpc": "2.0", "id": "run-1", "result": null}), "the result follows the last event");
    assert!(!events.is_empty(), "the run streams its events");
    for event in &events {
        assert_eq!(event["method"], "engine/runEvent");
        assert_eq!((&event["params"]["handle"], &event["params"]["id"]), (&json!("h1"), &json!("run-1")));
        assert!(event["params"]["event"]["event"].is_object(), "the RunResponse, nested whole: {event}");
    }
    assert!(json!(events).to_string().contains("getsExtra"), "the overlay's test ran");
    let exported = client.request(4, "engine/export", json!({"program": program})).await;
    assert_eq!(exported["result"], json!({"files": {EXTRA: EXTRA_TEST}}));
    let released = client.request(5, "engine/release", json!({"program": program})).await;
    assert_eq!(released["result"], json!({}));
    for (id, method) in [(6, "engine/release"), (7, "engine/run"), (8, "engine/export")] {
        let gone = client.request(id, method, json!({"program": program})).await;
        assert_eq!((error_code(&gone), &gone["error"]["data"]["code"]), (-32_000, &json!("not_found")), "{method}");
    }
    let (end, seen) = client.end().await;
    assert_eq!(end, SessionEnd::Closed);
    assert!(!json!(seen).to_string().contains(SECRET), "no message holds the project's secret");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_without_a_program_runs_the_files_on_disk() {
    let mut client = Client::initialized().await;
    client.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "engine/run", "params": {}})).await;
    let mut events = Vec::new();
    loop {
        let message = client.next().await;
        if message.get("id").is_some() {
            assert_eq!(message["result"], Value::Null, "{message}");
            break;
        }
        assert_eq!(message["params"]["handle"], "", "no handle given");
        events.push(message);
    }
    let text = json!(events).to_string();
    assert!(text.contains("listsUsers") && !text.contains("getsExtra"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_that_is_not_one_ends_the_session() {
    for frame in [
        "Content-Length: abc\r\n\r\n{}".to_owned(),
        format!("Content-Length: {}\r\n\r\n", u64::MAX),
        format!("Content-Length: {}\r\n\r\n", vc_contracts::MAX_FRAME + 1),
        format!("X-Long: {}\r\n\r\n", "a".repeat(2_000)),
        "\r\n".to_owned(),
    ] {
        let mut client = Client::initialized().await;
        client.to.write_all(frame.as_bytes()).await.unwrap();
        let reply = client.next().await;
        assert_eq!((error_code(&reply), &reply["id"]), (-32_700, &Value::Null), "{frame:.40}");
        let end = tokio::time::timeout(Duration::from_secs(20), client.session).await.unwrap().unwrap();
        assert_eq!(end, SessionEnd::Broken, "{frame:.40}");
    }
}

/// A service whose `Run` never ends and whose `Cancel` and `Release` answer at once.
fn slow_service() -> ConnectService {
    ConnectService::new("vibranium.engine.v1.EngineService")
        .server_stream("Run", |_: wire::RunRequest, _: Sink<wire::RunEvent>| {
            std::future::pending::<Result<(), ConnectError>>()
        })
        .unary("Cancel", |_: wire::CancelRequest| async { Ok(wire::CancelResponse::default()) })
        .unary("Release", |_: wire::ReleaseRequest| async { Ok(wire::ReleaseResponse::default()) })
}

#[tokio::test(flavor = "multi_thread")]
async fn past_the_most_calls_a_request_is_busy_while_cancel_and_release_go_through() {
    let mut client = Client::serving(slow_service(), tempfile::tempdir().unwrap());
    assert!(
        client.request(1, "initialize", json!({"contractVersion": CONTRACT_VERSION})).await.get("result").is_some()
    );
    for id in 0..64 {
        client.send(&json!({"jsonrpc": "2.0", "id": 100 + id, "method": "engine/run", "params": {}})).await;
    }
    let busy = client.request(2, "engine/run", json!({})).await;
    assert_eq!((error_code(&busy), &busy["id"]), (-32_001, &json!(2)), "{busy}");
    let cancelled = client.request(3, "engine/cancel", json!({"run": "h1", "level": "CANCEL_LEVEL_STOP"})).await;
    assert_eq!(cancelled, json!({"jsonrpc": "2.0", "id": 3, "result": {}}));
    let released = client.request(4, "engine/release", json!({"program": "p1"})).await;
    assert_eq!(released, json!({"jsonrpc": "2.0", "id": 4, "result": {}}));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_stdin_closes_the_session() {
    let client = Client::start();
    assert_eq!(client.end().await, (SessionEnd::Closed, Vec::new()));
}

#[test]
fn a_method_names_the_rpc_in_upper_camel_case() {
    assert_eq!(rpc_name("engine/compile").as_deref(), Some("Compile"));
    assert_eq!(rpc_name("engine/listRuns").as_deref(), Some("ListRuns"));
    for refused in ["engine/", "engine/Compile", "compile", "engine/list-runs", "engine/a/b", "engine/é"] {
        assert_eq!(rpc_name(refused), None, "{refused}");
    }
}

#[test]
fn a_version_has_a_major_only_when_it_is_numbers_and_dots() {
    assert_eq!(major("1.0.0"), Some(1));
    assert_eq!(major("12"), Some(12));
    for refused in ["", "v1", "1.x", "1..0", "-1.0", &"1.".repeat(40)] {
        assert_eq!(major(refused), None, "{refused}");
    }
}

#[test]
fn a_stream_message_is_nested_under_event_so_its_own_id_and_handle_are_kept() {
    let events = Events { method: "engine/callStreamEvent".to_owned(), handle: json!("h1"), id: json!(7) };
    let message = json!({"id": "its-own", "handle": "its-own", "opened": {}});
    let notification = events.notification(message.to_string().as_bytes());
    let params = json!({"handle": "h1", "id": 7, "event": message});
    assert_eq!(notification, json!({"jsonrpc": "2.0", "method": "engine/callStreamEvent", "params": params}));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_of_a_program_cannot_rerun_the_failed_tests_of_the_last_run() {
    let mut client = Client::initialized().await;
    let reply = client.request(2, "engine/compile", json!({"overlay": {EXTRA: EXTRA_TEST}})).await;
    let program = reply["result"]["program"].as_str().unwrap().to_owned();
    let refused = client.request(3, "engine/run", json!({"program": program, "failed": true})).await;
    assert_eq!((error_code(&refused), &refused["error"]["data"]["code"]), (-32_000, &json!("invalid_argument")));
    assert!(refused["error"]["message"].as_str().unwrap().contains("`failed`"), "{refused}");
}
