use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use vc_interfaces::{HistoryReader as _, RunFilter};
use vc_model::{Event, HttpResponse, RenderedRequest};
use vc_testkit::{FakeTransport, FakeVcs, MemoryCompileCache, MemoryEnvironment, MemoryHistory, MemorySources, status};

use super::Capture;
use crate::{CallRequest, Engine, EngineBuilder, RunFeed, RunReport, RunRequest, RunWatch, interrupts};

const CONFIG: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nlimits: {concurrency: 8}\n",
);
const USERS: (&str, &[u8]) = (
    "services/users/users.api.yaml",
    b"baseUrl: ${var.baseUrl}\napis:\n  - id: slow\n    path: /slow\n  - id: list\n    path: /users\n",
);
/// The first file in plan order, whose test waits on `/slow`.
const ACCOUNTS: (&str, &[u8]) =
    ("services/accounts/flow.test.yaml", b"tests:\n  - id: waitsLong\n    call: users#slow\n");
/// The second, whose tests answer at once, so without plan order they finish first.
const USERS_CRUD: (&str, &[u8]) = (
    "services/users/crud.test.yaml",
    b"tests:\n  - id: listsUsers\n    call: users#list\n  - id: listsAgain\n    call: users#list\n    repeat: 2\n",
);

/// `/slow` answers 40 ms late, anything else at once.
fn answer(request: &RenderedRequest, _: usize) -> HttpResponse {
    if request.uri.path() == "/slow" {
        std::thread::sleep(Duration::from_millis(40));
    }
    status(200)
}

/// An engine over the project with no clock given, captured when `capture` says, and its history.
fn engine(capture: Option<Capture>) -> (Engine, Arc<MemoryHistory>) {
    let history = Arc::new(MemoryHistory::new());
    let builder = EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(&[CONFIG, USERS, ACCOUNTS, USERS_CRUD])))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .vcs(Arc::new(FakeVcs::default()))
        .transport(Arc::new(FakeTransport::new(|request, call| Ok(answer(request, call)))))
        .history(history.clone(), history.clone());
    let builder = match capture {
        Some(capture) => builder.capture(capture),
        None => builder,
    };
    (builder.build().unwrap(), history)
}

/// Runs every test in `engine` and gives its report and every event the watch saw.
async fn watched(engine: &Engine) -> (RunReport, Vec<Event>) {
    let (sender, mut feed) = mpsc::channel(4096);
    let request = RunRequest { watch: Some(RunWatch::new(sender)), ..RunRequest::default() };
    let report = engine.run(&request, interrupts().1).await.unwrap();
    let mut events = Vec::new();
    while let Some(next) = feed.recv().await {
        match next {
            RunFeed::Event(sequenced) => events.push(sequenced.event),
            RunFeed::Done(_) => break,
            _ => {}
        }
    }
    (report, events)
}

/// A captured run's events and its stored start and end.
async fn captured_take() -> (Vec<Event>, u64, (u64, Option<u64>)) {
    let (engine, history) = engine(Some(Capture::at(Capture::DEFAULT_START_MS)));
    let (report, events) = watched(&engine).await;
    let run = history.runs(10, &RunFilter::default()).unwrap().remove(0);
    (events, report.seed, (run.start.started_ms, run.finished_ms))
}

fn durations(events: &[Event]) -> Vec<Duration> {
    let finished = |event: &Event| match event {
        Event::TestFinished { result } => Some(result.duration),
        Event::Exchanged { exchange, .. } => Some(exchange.timing.total),
        _ => None,
    };
    events.iter().filter_map(finished).collect()
}

#[test]
fn the_setting_turns_it_off_on_or_on_from_a_time() {
    assert_eq!(Capture::from_setting(None), None);
    assert_eq!(Capture::from_setting(Some("")), None);
    assert_eq!(Capture::from_setting(Some(" 0 ")), None);
    assert_eq!(Capture::from_setting(Some("1")), Some(Capture::at(Capture::DEFAULT_START_MS)));
    assert_eq!(Capture::from_setting(Some("yes")), Some(Capture::at(Capture::DEFAULT_START_MS)));
    assert_eq!(Capture::from_setting(Some("1793614620000")).map(Capture::start_ms), Some(1_793_614_620_000));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_captured_runs_publish_store_and_draw_the_same() {
    let (first, second) = (captured_take().await, captured_take().await);
    assert_eq!(first, second);
    let (events, seed, (started, finished)) = first;
    assert_eq!(seed, 42, "no --seed draws from 42");
    assert_eq!(started, Capture::DEFAULT_START_MS);
    assert!(finished.is_some_and(|finished| finished > started), "the stepping clock moved on");
    let shown = durations(&events);
    assert_eq!(shown.len(), 8, "four instances and their four calls");
    assert!(shown.iter().all(|duration| (12..=213).contains(&duration.as_millis())), "{shown:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_captured_run_runs_its_files_in_plan_order_one_test_at_a_time() {
    let (captured, _) = engine(Some(Capture::at(Capture::DEFAULT_START_MS)));
    let (_, events) = watched(&captured).await;
    let files: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::FileStarted { file } => Some(("started", *file)),
            Event::FileFinished { file, .. } => Some(("finished", *file)),
            _ => None,
        })
        .collect();
    let kinds: Vec<_> = files.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, ["started", "finished", "started", "finished"], "{files:?}");
    let (uncaptured, _) = engine(None);
    let (_, events) = watched(&uncaptured).await;
    let first_finished = events.iter().position(|event| matches!(event, Event::FileFinished { .. }));
    let second_started = events.iter().rposition(|event| matches!(event, Event::FileStarted { .. }));
    assert!(second_started < first_finished, "without capture both files start at once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_captured_call_shows_a_steady_time() {
    let (engine, _) = engine(Some(Capture::at(Capture::DEFAULT_START_MS)));
    let call = CallRequest { api: "users#slow".into(), ..CallRequest::default() };
    let (first, second) = (engine.call(&call).await.unwrap(), engine.call(&call).await.unwrap());
    let total = |report: &crate::CallReport| report.exchange.as_ref().map(|exchange| exchange.timing.total);
    assert_eq!(total(&first), total(&second));
    assert!(total(&first).is_some_and(|total| (12..=71).contains(&total.as_millis())));
    assert_eq!(first.text, second.text);
}
