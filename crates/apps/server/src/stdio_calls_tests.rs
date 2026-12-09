use std::time::Duration;

use serde_json::json;
use tokio::io::AsyncWriteExt as _;
use tokio::sync::mpsc;
use vc_contracts::engine::v1 as wire;

use super::tests::{Client, error_code};
use super::{CONTRACT_VERSION, SessionEnd};
use crate::{Code, ConnectError, ConnectService, Sink};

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
    let mut client = initialized(slow_service()).await;
    runs(&mut client, 100, 64).await;
    let busy = client.request(2, "engine/run", json!({})).await;
    assert_eq!((error_code(&busy), &busy["id"]), (-32_001, &json!(2)), "{busy}");
    let cancelled = client.request(3, "engine/cancel", json!({"run": "h1", "level": "CANCEL_LEVEL_STOP"})).await;
    assert_eq!(cancelled, json!({"jsonrpc": "2.0", "id": 3, "result": {}}));
    let released = client.request(4, "engine/release", json!({"program": "p1"})).await;
    assert_eq!(released, json!({"jsonrpc": "2.0", "id": 4, "result": {}}));
}

/// A client of `service` whose session is initialized.
async fn initialized(service: ConnectService) -> Client {
    let mut client = Client::serving(service, tempfile::tempdir().unwrap());
    let reply = client.request(1, "initialize", json!({"contractVersion": CONTRACT_VERSION})).await;
    assert!(reply.get("result").is_some(), "{reply}");
    client
}

/// Sends `count` `engine/run` requests, with ids from `first`.
async fn runs(client: &mut Client, first: i64, count: i64) {
    for id in first..first + count {
        client.send(&json!({"jsonrpc": "2.0", "id": id, "method": "engine/run", "params": {}})).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_and_release_in_flight_do_not_count_against_the_most_calls() {
    let service = ConnectService::new("vibranium.engine.v1.EngineService")
        .server_stream("Run", |_: wire::RunRequest, _: Sink<wire::RunEvent>| {
            std::future::pending::<Result<(), ConnectError>>()
        })
        .unary("Release", |_: wire::ReleaseRequest| {
            std::future::pending::<Result<wire::ReleaseResponse, ConnectError>>()
        });
    let mut client = initialized(service).await;
    for id in [2, 3] {
        client
            .send(&json!({"jsonrpc": "2.0", "id": id, "method": "engine/release", "params": {"program": "p1"}}))
            .await;
    }
    runs(&mut client, 100, 65).await;
    let busy = client.next().await;
    assert_eq!((error_code(&busy), &busy["id"]), (-32_001, &json!(164)), "only the 65th run is busy: {busy}");
}

/// A service whose `Run` streams events until its client goes, telling `ticks` of each one,
/// and whose `Cancel` tells `cancels`.
fn flooding_service(ticks: mpsc::UnboundedSender<()>, cancels: mpsc::UnboundedSender<()>) -> ConnectService {
    ConnectService::new("vibranium.engine.v1.EngineService")
        .server_stream("Run", move |_: wire::RunRequest, sink: Sink<wire::RunEvent>| {
            let ticks = ticks.clone();
            async move {
                let event = wire::RunEvent { seq: 1, ..Default::default() };
                while sink.send(&event).await.is_ok() && ticks.send(()).is_ok() {}
                Ok(())
            }
        })
        .unary("Cancel", move |_: wire::CancelRequest| {
            let cancels = cancels.clone();
            async move {
                cancels
                    .send(())
                    .map(|()| wire::CancelResponse::default())
                    .map_err(|_| ConnectError::new(Code::Internal, "gone"))
            }
        })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_stops_reading_stdout_can_still_cancel() {
    let ((ticks, mut ticked), (cancels, mut cancelled)) = (mpsc::unbounded_channel(), mpsc::unbounded_channel());
    let mut client = initialized(flooding_service(ticks, cancels)).await;
    runs(&mut client, 100, 64).await;
    while tokio::time::timeout(Duration::from_millis(300), ticked.recv()).await.is_ok() {}
    runs(&mut client, 200, 3).await;
    client.send(&json!({"jsonrpc": "2.0", "id": 3, "method": "engine/cancel", "params": {"run": "h1"}})).await;
    let cancel = tokio::time::timeout(Duration::from_secs(10), cancelled.recv()).await;
    assert_eq!(cancel, Ok(Some(())), "the cancel was read while stdout was full");
}

#[tokio::test(start_paused = true)]
async fn a_session_whose_client_stopped_reading_stdout_still_ends_once_stdin_does() {
    let ((ticks, mut ticked), (cancels, _cancelled)) = (mpsc::unbounded_channel(), mpsc::unbounded_channel());
    let mut client = initialized(flooding_service(ticks, cancels)).await;
    runs(&mut client, 100, 1).await;
    while tokio::time::timeout(Duration::from_millis(300), ticked.recv()).await.is_ok() {}
    client.to.shutdown().await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(60), &mut client.session).await;
    assert!(matches!(ended, Ok(Ok(SessionEnd::Closed))), "the session ends after its grace: {ended:?}");
}

#[tokio::test(start_paused = true)]
async fn an_answer_a_call_makes_at_the_end_of_its_grace_still_goes_out() {
    let service =
        ConnectService::new("vibranium.engine.v1.EngineService").unary("Release", |_: wire::ReleaseRequest| async {
            tokio::time::sleep(Duration::from_millis(4_900)).await;
            Ok(wire::ReleaseResponse::default())
        });
    let mut client = Client::serving_through(service, tempfile::tempdir().unwrap(), 16);
    let reply = client.request(1, "initialize", json!({"contractVersion": CONTRACT_VERSION})).await;
    assert!(reply.get("result").is_some(), "{reply}");
    client.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "engine/release", "params": {}})).await;
    client.to.shutdown().await.unwrap();
    tokio::time::sleep(Duration::from_millis(5_500)).await;
    let released = client.next().await;
    assert_eq!(released, json!({"jsonrpc": "2.0", "id": 2, "result": {}}), "flushed after the calls' grace");
}
