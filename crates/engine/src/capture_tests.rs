use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use vc_interfaces::{HistoryReader as _, RunFilter};
use vc_model::{Event, HttpResponse, RenderedRequest};
use vc_testkit::{FakeTransport, FakeVcs, MemoryCompileCache, MemoryEnvironment, MemoryHistory, MemorySources, status};

use super::Capture;
use crate::{
    CallRequest, Engine, EngineBuilder, LoadRequest, LoadWatch, RunFeed, RunReport, RunRequest, RunWatch, interrupts,
};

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

/// A load scenario `users.peak`: one user listing users for a second.
const PEAK: (&str, &[u8]) = (
    "load/users/peak.load.yaml",
    b"mix:\n  - {test: users.crud#listsUsers, weight: 1}\nstages:\n  - {duration: 1s, users: 1}\nthinkTime: 100ms\n",
);

/// `/slow` answers 40 ms late, anything else at once.
fn answer(request: &RenderedRequest, _: usize) -> HttpResponse {
    if request.uri.path() == "/slow" {
        std::thread::sleep(Duration::from_millis(40));
    }
    status(200)
}

/// Until a `/slow` call (the first file's) and a `/users` call (the second's) have been in flight
/// at once, each call waits for the other kind (at most 10 s), and `overlapped` is set when that
/// happens: true only when the two files' calls ran together, whichever came first. The event
/// order cannot show that, since a file's events are sent from its own task. The wait runs in
/// `block_in_place`, so the runtime moves the blocked worker's queued tasks to another thread.
fn overlapping(
    overlapped: Arc<AtomicBool>,
) -> impl Fn(&RenderedRequest, usize) -> HttpResponse + Send + Sync + 'static {
    let (slow, users) = (AtomicUsize::new(0), AtomicUsize::new(0));
    move |request, _| {
        let (mine, other) = if request.uri.path() == "/slow" { (&slow, &users) } else { (&users, &slow) };
        mine.fetch_add(1, Ordering::SeqCst);
        tokio::task::block_in_place(|| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !overlapped.load(Ordering::SeqCst) && Instant::now() < deadline {
                if other.load(Ordering::SeqCst) > 0 {
                    overlapped.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        mine.fetch_sub(1, Ordering::SeqCst);
        status(200)
    }
}

/// An engine over the project with no clock given, captured when `capture` says, and its history.
fn engine(capture: Option<Capture>) -> (Engine, Arc<MemoryHistory>) {
    engine_over(capture, &[CONFIG, USERS, ACCOUNTS, USERS_CRUD], answer)
}

/// An engine over `files` as [`engine`] makes it, its calls answered by `respond`, and its
/// history.
fn engine_over(
    capture: Option<Capture>,
    files: &[(&str, &[u8])],
    respond: impl Fn(&RenderedRequest, usize) -> HttpResponse + Send + Sync + 'static,
) -> (Engine, Arc<MemoryHistory>) {
    let history = Arc::new(MemoryHistory::new());
    let builder = EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(files)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .vcs(Arc::new(FakeVcs::default()))
        .transport(Arc::new(FakeTransport::new(move |request, call| Ok(respond(request, call)))))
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

// More workers than the run's four calls, each of which `overlapping` holds while it waits.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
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
    let overlapped = Arc::new(AtomicBool::new(false));
    let (uncaptured, _) =
        engine_over(None, &[CONFIG, USERS, ACCOUNTS, USERS_CRUD], overlapping(Arc::clone(&overlapped)));
    watched(&uncaptured).await;
    assert!(overlapped.load(Ordering::SeqCst), "without capture both files' calls are in flight at once");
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

/// A load run is out of capture's reach (D1660): its CPU use and length are timed in real time,
/// not by the stepping clock, though it still starts at the captured time.
#[tokio::test(flavor = "multi_thread")]
async fn a_captured_load_run_is_timed_in_real_time() {
    let (engine, history) =
        engine_over(Some(Capture::at(Capture::DEFAULT_START_MS)), &[CONFIG, USERS, USERS_CRUD, PEAK], answer);
    let (ticks, mut heard) = mpsc::channel(64);
    let request = LoadRequest { scenario: "users.peak".to_owned(), ..LoadRequest::default() };
    let report = engine.load(&request, LoadWatch { interrupts: interrupts().1, ticks: Some(ticks) }).await.unwrap();
    assert_eq!(report.exit, 0, "{report:?}");
    let run = history.runs(10, &RunFilter::default()).unwrap().remove(0);
    assert_eq!(run.start.started_ms, Capture::DEFAULT_START_MS);
    let length = run.finished_ms.map(|finished| finished - run.start.started_ms);
    assert!(length.is_some_and(|length| length >= 900), "a 1 s run lasted {length:?} ms");
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let ceiling = u32::try_from(cores * 100).unwrap_or(u32::MAX);
    while let Ok(tick) = heard.try_recv() {
        let Event::LoadTick { host, .. } = tick else { continue };
        assert!(host.cpu_percent.is_none_or(|cpu| cpu <= ceiling), "{host:?} over {cores} cores");
    }
}
