use std::fs;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, header};
use http_body_util::BodyExt as _;
use tokio::sync::mpsc;
use tower::ServiceExt as _;
use vc_contracts::engine::v1 as wire;

use super::{RunKind, RunNotice, RunOutcome, selection_label};
use crate::EngineApi;
use crate::engine_fixture::{CONFIG, loaded, project};
use crate::envelope;
use crate::scheduler::{Fired, fire};

/// Calls the streaming `method` with `request` on `api`'s service and reads the stream to its end.
async fn streamed(api: EngineApi, (method, request): (&str, Vec<u8>)) {
    let call = Request::post(format!("/api/vibranium.engine.v1.EngineService/{method}"))
        .header(header::CONTENT_TYPE, "application/connect+proto")
        .body(Body::from(envelope::message(&request)))
        .unwrap();
    let answer = api.into_service().into_router().oneshot(call).await.unwrap();
    drop(answer.into_body().collect().await.unwrap());
}

/// `api` telling a channel, and its receiver.
fn telling(api: Arc<EngineApi>) -> (EngineApi, mpsc::UnboundedReceiver<RunNotice>) {
    let (sender, notices) = mpsc::unbounded_channel();
    (Arc::into_inner(api).unwrap().run_notices(sender), notices)
}

/// The next two notices, waiting for each.
async fn two(notices: &mut mpsc::UnboundedReceiver<RunNotice>) -> [RunNotice; 2] {
    let mut next = async || tokio::time::timeout(Duration::from_secs(30), notices.recv()).await.unwrap().unwrap();
    [next().await, next().await]
}

fn run_of(ids: &[&str]) -> Vec<u8> {
    let selection = wire::Selection { ids: ids.iter().map(|id| (*id).to_owned()).collect(), ..Default::default() };
    prost::Message::encode_to_vec(&wire::RunRequest { selection: Some(selection), ..Default::default() })
}

#[test]
fn an_exit_code_reads_as_its_outcome() {
    let outcomes = [0, 1, 2, 3, 130, 70, 4].map(RunOutcome::from_exit);
    let expected = [
        RunOutcome::Passed,
        RunOutcome::Failed,
        RunOutcome::NothingRan,
        RunOutcome::Breached,
        RunOutcome::Cancelled,
        RunOutcome::Error,
        RunOutcome::Error,
    ];
    assert_eq!(outcomes, expected);
}

#[test]
fn a_selection_is_labelled_by_its_ids_paths_and_tags_never_its_grep() {
    let selection = wire::Selection {
        ids: vec!["users.crud".into()],
        paths: vec!["services/orders".into()],
        tags: vec!["smoke".into()],
        grep: Some("secret words".into()),
        ..Default::default()
    };
    assert_eq!(selection_label(Some(&selection)), "users.crud services/orders smoke");
    assert_eq!(selection_label(None), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_says_it_started_then_how_it_ended() {
    let (_dir, api) = project();
    let (api, mut notices) = telling(api);
    streamed(api, ("Run", run_of(&["users.crud"]))).await;
    let [started, ended] = two(&mut notices).await;
    assert_eq!(started, RunNotice::Started { kind: RunKind::Run, label: "users.crud".into() });
    let RunNotice::Ended { kind, label, outcome, run, .. } = ended else { panic!("{ended:?}") };
    assert_eq!((kind, label.as_str(), outcome), (RunKind::Run, "users.crud", RunOutcome::Failed));
    assert!(run.is_some(), "the run is recorded in the history");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_run_says_it_started_then_how_it_ended() {
    let (_dir, api) = loaded();
    let (api, mut notices) = telling(api);
    let request = wire::RunLoadRequest { scenario: "users.peak".into(), seed: Some(7), ..Default::default() };
    streamed(api, ("RunLoad", prost::Message::encode_to_vec(&request))).await;
    let [started, ended] = two(&mut notices).await;
    assert_eq!(started, RunNotice::Started { kind: RunKind::Load, label: "users.peak".into() });
    let RunNotice::Ended { kind, outcome, run, .. } = ended else { panic!("{ended:?}") };
    assert_eq!((kind, outcome), (RunKind::Load, RunOutcome::Passed));
    assert!(run.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scheduled_run_says_it_started_then_how_it_ended() {
    let (dir, api) = project();
    let schedule = "schedules:\n  - id: nightly\n    cron: 0 2 * * *\n    selectors: [users.crud]\n";
    fs::write(dir.path().join("vibranium.config.yaml"), format!("{CONFIG}{schedule}")).unwrap();
    let (api, mut notices) = telling(api);
    assert_eq!(fire(&Arc::new(api), 7_200_000, &mut Fired::default()).await, ["nightly"]);
    let [started, ended] = two(&mut notices).await;
    assert_eq!(started, RunNotice::Started { kind: RunKind::Scheduled, label: "nightly".into() });
    let RunNotice::Ended { kind, label, outcome, .. } = ended else { panic!("{ended:?}") };
    assert_eq!((kind, label.as_str(), outcome), (RunKind::Scheduled, "nightly", RunOutcome::Failed));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unread_channel_drops_no_notice_and_a_closed_one_never_holds_a_run_back() {
    let (_unread_dir, api) = project();
    let (api, mut notices) = telling(api);
    let ran = tokio::time::timeout(Duration::from_secs(30), streamed(api, ("Run", run_of(&[])))).await;
    assert!(ran.is_ok(), "the run ended though nobody read the notices");
    assert!(matches!(notices.recv().await, Some(RunNotice::Started { .. })));
    assert!(matches!(notices.recv().await, Some(RunNotice::Ended { .. })), "the end is kept for the count");
    let (_closed_dir, api) = project();
    let (api, notices) = telling(api);
    drop(notices);
    let ran = tokio::time::timeout(Duration::from_secs(30), streamed(api, ("Run", run_of(&[])))).await;
    assert!(ran.is_ok(), "the run ended though nobody listens");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_api_nobody_asked_for_notices_runs_as_before() {
    let (_dir, api) = project();
    let api = Arc::into_inner(api).unwrap();
    let ran = tokio::time::timeout(Duration::from_secs(30), streamed(api, ("Run", run_of(&[])))).await;
    assert!(ran.is_ok());
}
