use std::io;
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt as _;
use prost::Message as _;
use serde_json::Value;
use tokio::sync::mpsc::{self, UnboundedReceiver};
use tower::ServiceExt as _;
use vc_contracts::engine::v1 as wire;
use vc_contracts::engine::v1::run_event::Kind;

use super::{Runs, cancel, named};
use crate::engine_fixture::{CONFIG, project};
use crate::{Code, envelope};

const SERVICE: &str = "/api/vibranium.engine.v1.EngineService";

/// A server on a free local port that takes every connection, says so, and never answers;
/// its base URL, and where it says so.
fn hanging_server() -> (String, UnboundedReceiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tell, told) = mpsc::unbounded_channel();
    thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            tell.send(()).ok();
            thread::spawn(move || io::copy(&mut socket, &mut io::sink()));
        }
    });
    (url, told)
}

/// The service over the fixture project, its api on a server that never answers, and where
/// that server says a request has reached it.
fn hanging() -> (tempfile::TempDir, Router, UnboundedReceiver<()>) {
    let (dir, api) = project();
    let (url, reached) = hanging_server();
    std::fs::write(dir.path().join("vibranium.config.yaml"), CONFIG.replace("http://127.0.0.1:9", &url)).unwrap();
    (dir, std::sync::Arc::into_inner(api).unwrap().into_service().into_router(), reached)
}

/// Waits until a run's request has reached the hanging server, so the run is in flight.
async fn in_flight(reached: &mut UnboundedReceiver<()>) {
    let arrived = tokio::time::timeout(Duration::from_secs(10), reached.recv()).await;
    assert!(matches!(arrived, Ok(Some(()))), "no request reached the server");
}

/// `Run` with `handle`, to its end: its events and its end-stream JSON.
async fn run(router: Router, handle: &str) -> (Vec<wire::RunEvent>, Value) {
    let request = wire::RunRequest { handle: handle.to_owned(), ..wire::RunRequest::default() };
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{SERVICE}/Run"))
        .header(header::CONTENT_TYPE, "application/connect+proto")
        .body(Body::from(envelope::message(&request.encode_to_vec())))
        .unwrap();
    let body = router.oneshot(request).await.unwrap().into_body().collect().await.unwrap().to_bytes();
    parse(&body)
}

/// A stream's events, then its end-stream JSON.
fn parse(mut body: &[u8]) -> (Vec<wire::RunEvent>, Value) {
    let mut events = Vec::new();
    while let [flags, a, b, c, d, rest @ ..] = body {
        let (payload, next) = rest.split_at(usize::try_from(u32::from_be_bytes([*a, *b, *c, *d])).unwrap());
        if *flags == 2 {
            return (events, serde_json::from_slice(payload).unwrap());
        }
        events.extend(wire::RunResponse::decode(payload).unwrap().event);
        body = next;
    }
    panic!("the stream ended without its end-stream frame");
}

/// `Cancel` of `handle` at `level`: its HTTP status.
async fn cancelled(router: &Router, handle: &str, level: wire::CancelLevel) -> StatusCode {
    let request = wire::CancelRequest { run: handle.to_owned(), level: level.into() };
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{SERVICE}/Cancel"))
        .header(header::CONTENT_TYPE, "application/proto")
        .body(Body::from(request.encode_to_vec()))
        .unwrap();
    router.clone().oneshot(request).await.unwrap().status()
}

/// The exit code of the report a run's stream ended with.
fn exit(events: &[wire::RunEvent]) -> u32 {
    let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!("{events:?}") };
    report.exit
}

#[tokio::test(flavor = "multi_thread")]
async fn an_abandon_ends_a_hung_run_at_once_as_cancelled() {
    let (_dir, router, mut reached) = hanging();
    let running = tokio::spawn(run(router.clone(), "run-1"));
    in_flight(&mut reached).await;
    assert_eq!(cancelled(&router, "run-1", wire::CancelLevel::Abandon).await, StatusCode::OK);
    let (events, end) = tokio::time::timeout(Duration::from_secs(4), running).await.unwrap().unwrap();
    assert_eq!((exit(&events), end), (130, serde_json::json!({})), "inside the 5 s grace period");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_stop_ends_the_grace_period_as_a_second_ctrl_c() {
    let (_dir, router, mut reached) = hanging();
    let running = tokio::spawn(run(router.clone(), "run-2"));
    in_flight(&mut reached).await;
    assert_eq!(cancelled(&router, "run-2", wire::CancelLevel::Stop).await, StatusCode::OK);
    assert_eq!(cancelled(&router, "run-2", wire::CancelLevel::Stop).await, StatusCode::OK);
    let (events, _) = tokio::time::timeout(Duration::from_secs(4), running).await.unwrap().unwrap();
    assert_eq!(exit(&events), 130);
    assert_eq!(cancelled(&router, "run-2", wire::CancelLevel::Stop).await, StatusCode::NOT_FOUND, "forgotten");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_handle_a_running_run_holds_is_refused_and_a_finished_one_is_free_again() {
    let (_dir, router, mut reached) = hanging();
    let running = tokio::spawn(run(router.clone(), "twice"));
    in_flight(&mut reached).await;
    let (events, end) = run(router.clone(), "twice").await;
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(end["error"]["code"], "already_exists", "{end}");
    assert_eq!(cancelled(&router, "twice", wire::CancelLevel::Abandon).await, StatusCode::OK);
    drop(tokio::time::timeout(Duration::from_secs(4), running).await.unwrap().unwrap());
    let again = tokio::spawn(run(router.clone(), "twice"));
    in_flight(&mut reached).await;
    assert_eq!(cancelled(&router, "twice", wire::CancelLevel::Abandon).await, StatusCode::OK);
    assert_eq!(exit(&again.await.unwrap().0), 130);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_sent_together_with_its_run_stops_it_once_it_opens() {
    let (_dir, router, mut reached) = hanging();
    let late = async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        run(router.clone(), "early").await
    };
    let both = async { tokio::join!(cancelled(&router, "early", wire::CancelLevel::Abandon), late) };
    let (status, (_, end)) = tokio::time::timeout(Duration::from_secs(4), both).await.unwrap();
    assert_eq!((status, end), (StatusCode::OK, serde_json::json!({})), "the hung run was stopped");
    assert!(reached.try_recv().is_err(), "stopped before its request was sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_handle_that_is_not_one_ends_the_stream_before_the_run() {
    let (_dir, router, _reached) = hanging();
    let (events, end) = run(router, "../a b").await;
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(end["error"]["code"], "invalid_argument", "{end}");
}

#[tokio::test]
async fn a_cancel_names_its_level_and_a_run_that_is_running() {
    let (_dir, api) = project();
    let ask = |run: &str, level: wire::CancelLevel| wire::CancelRequest { run: run.to_owned(), level: level.into() };
    let refused = cancel(api.clone(), ask("run-1", wire::CancelLevel::Unspecified)).await.unwrap_err();
    assert_eq!(refused.code, Code::InvalidArgument, "{refused:?}");
    let gone = cancel(api.clone(), ask("run-1", wire::CancelLevel::Stop)).await.unwrap_err();
    assert_eq!((gone.code, gone.message.as_str()), (Code::NotFound, "no run `run-1` is running"));
    let long = "a".repeat(65);
    assert_eq!(cancel(api, ask(&long, wire::CancelLevel::Stop)).await.unwrap_err().code, Code::InvalidArgument);
}

#[tokio::test]
async fn the_keeper_keeps_a_run_until_it_returns_and_never_an_unnamed_one() {
    let runs = Runs::spawn(&tokio::runtime::Handle::current());
    let (interrupter, interrupts) = vc_engine::interrupts();
    runs.open("", &interrupter).await.unwrap();
    assert!(runs.find(String::new()).await.is_none());
    runs.open("run-1", &interrupter).await.unwrap();
    assert_eq!(runs.open("run-1", &interrupter).await.unwrap_err().code, Code::AlreadyExists);
    assert!(runs.find("run-1".to_owned()).await.is_some());
    drop(interrupts);
    assert!(runs.find("run-1".to_owned()).await.is_none());
    runs.open("run-1", &interrupter).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_find_waits_a_moment_for_its_run_to_open_and_then_gives_up() {
    let runs = std::sync::Arc::new(Runs::spawn(&tokio::runtime::Handle::current()));
    let finding = tokio::spawn({
        let runs = runs.clone();
        async move { runs.find("late".to_owned()).await.is_some() }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (interrupter, _interrupts) = vc_engine::interrupts();
    runs.open("late", &interrupter).await.unwrap();
    assert!(finding.await.unwrap(), "found once it opened");
    let started = tokio::time::Instant::now();
    assert!(runs.find("never".to_owned()).await.is_none());
    assert_eq!(started.elapsed(), Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn a_late_cancel_for_a_run_that_returned_never_stops_the_next_run_with_its_handle() {
    let runs = std::sync::Arc::new(Runs::spawn(&tokio::runtime::Handle::current()));
    let (first, interrupts) = vc_engine::interrupts();
    runs.open("again", &first).await.unwrap();
    drop(interrupts);
    let started = tokio::time::Instant::now();
    let finding = tokio::spawn({
        let runs = runs.clone();
        async move { runs.find("again".to_owned()).await.is_some() }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (next, _interrupts) = vc_engine::interrupts();
    runs.open("again", &next).await.unwrap();
    assert!(!finding.await.unwrap(), "the cancel was for the run that returned");
    assert_eq!(started.elapsed(), Duration::from_millis(100), "and it said so at once");
    assert!(runs.find("again".to_owned()).await.is_some(), "a cancel sent now finds the next run");
}

#[test]
fn once_the_runtime_stops_no_run_is_kept() {
    let stopped = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let runs = Runs::spawn(stopped.handle());
    drop(stopped);
    let (interrupter, _interrupts) = vc_engine::interrupts();
    let opened = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(runs.open("a", &interrupter));
    assert_eq!(opened.unwrap_err().code, Code::Unavailable);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_stop_leaves_a_hung_run_its_grace_period_and_an_abandon_then_ends_it() {
    let (_dir, router, mut reached) = hanging();
    let mut running = tokio::spawn(run(router.clone(), "run-3"));
    in_flight(&mut reached).await;
    assert_eq!(cancelled(&router, "run-3", wire::CancelLevel::Stop).await, StatusCode::OK);
    let graced = tokio::time::timeout(Duration::from_secs(1), &mut running).await;
    assert!(graced.is_err(), "a stop waits up to 5 s for the run to finish its request");
    assert_eq!(cancelled(&router, "run-3", wire::CancelLevel::Abandon).await, StatusCode::OK);
    let (events, _) = tokio::time::timeout(Duration::from_secs(4), running).await.unwrap().unwrap();
    assert_eq!(exit(&events), 130);
}

#[test]
fn a_handle_is_at_most_64_ascii_letters_digits_dashes_and_underscores() {
    let longest = "a".repeat(64);
    for handle in ["", "run-1", "Run_2", "0", longest.as_str()] {
        assert!(named(handle).is_ok(), "{handle}");
    }
    let too_long = "a".repeat(65);
    for handle in ["a.b", "a/b", "../a", "a b", "é", "run\n", too_long.as_str()] {
        let refused = named(handle).unwrap_err();
        assert_eq!(refused.code, Code::InvalidArgument, "{handle}");
        assert_eq!(refused.message, "a run's `handle` is at most 64 ASCII letters, digits, `-` and `_`");
    }
}
