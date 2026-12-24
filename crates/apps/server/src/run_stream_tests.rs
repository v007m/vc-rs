use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, header};
use http_body_util::BodyExt as _;
use prost::Message as _;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use vc_contracts::engine::v1 as wire;
use vc_contracts::engine::v1::run_event::Kind;
use vc_contracts::results::v1 as results;
use vc_engine::{Event, RunFeed, RunStatus, Sequenced, Totals};

use crate::EngineApi;
use crate::engine_fixture::{CONFIG, SECRET, large_body_server, project};
use crate::envelope;
use crate::wire_events::WireFeed;

const RUN: &str = "/api/vibranium.engine.v1.EngineService/Run";

/// The whole stream `Run` answers `request` with, over the fixture project.
async fn stream(request: &wire::RunRequest) -> Vec<u8> {
    let (_dir, api) = project();
    stream_from(api, request).await
}

/// The whole stream `Run` answers `request` with, over `api`.
pub(super) async fn stream_from(api: Arc<EngineApi>, request: &wire::RunRequest) -> Vec<u8> {
    let router = Arc::into_inner(api).unwrap().into_service().into_router();
    let request = Request::builder()
        .method(Method::POST)
        .uri(RUN)
        .header(header::CONTENT_TYPE, "application/connect+proto")
        .body(Body::from(envelope::message(&request.encode_to_vec())))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    response.into_body().collect().await.unwrap().to_bytes().to_vec()
}

/// The stream's events, then its end-stream JSON.
pub(super) fn parse(mut body: &[u8]) -> (Vec<wire::RunEvent>, Value) {
    let mut events = Vec::new();
    while let [flags, a, b, c, d, rest @ ..] = body {
        let length = usize::try_from(u32::from_be_bytes([*a, *b, *c, *d])).unwrap();
        let (payload, next) = rest.split_at(length);
        if *flags == 2 {
            assert!(next.is_empty(), "frames after the end-stream");
            return (events, serde_json::from_slice(payload).unwrap());
        }
        events.extend(wire::RunResponse::decode(payload).unwrap().event);
        body = next;
    }
    panic!("the stream ended without its end-stream frame");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_streams_its_start_and_plan_first_and_its_report_last() {
    let body = stream(&wire::RunRequest::default()).await;
    assert!(!body.windows(SECRET.len()).any(|found| found == SECRET.as_bytes()));
    let (events, end) = parse(&body);
    assert_eq!(end, json!({}));
    let kinds: Vec<&Kind> = events.iter().filter_map(|event| event.kind.as_ref()).collect();
    let [Kind::RunStarted(started), Kind::RunPlanned(planned), .., Kind::Report(report)] = kinds.as_slice() else {
        panic!("{events:?}")
    };
    assert_eq!((started.files, started.instances, report.exit), (1, 1, 1));
    assert!(started.started_ms > 0);
    let [instance] = planned.instances.as_slice() else { panic!("{planned:?}") };
    assert_eq!((instance.test.as_str(), instance.label.as_str()), ("users.crud#listsUsers", "users.crud#listsUsers"));
    assert!(kinds.iter().any(|kind| matches!(kind, Kind::RunFinished(_))));
    let finished = |kind: &&Kind| if let Kind::TestFinished(found) = kind { found.test.clone() } else { None };
    let test = kinds.iter().find_map(finished).unwrap();
    assert_eq!((test.id.as_str(), test.status()), ("users.crud#listsUsers", results::TestStatus::Failed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_test_carries_how_long_it_ran() {
    let (events, _) = parse(&stream(&wire::RunRequest::default()).await);
    let finished = |event: &wire::RunEvent| match &event.kind {
        Some(Kind::TestFinished(found)) => found.test.clone(),
        _ => None,
    };
    let test = events.iter().find_map(finished).unwrap();
    assert!(test.duration_ms > 0.0, "{test:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_test_names_its_instance_in_the_plan() {
    let (events, _) = parse(&stream(&wire::RunRequest::default()).await);
    let planned = events.iter().find_map(|event| match &event.kind {
        Some(Kind::RunPlanned(plan)) => plan.instances.first().map(|instance| instance.instance),
        _ => None,
    });
    let finished = events.iter().find_map(|event| match &event.kind {
        Some(Kind::TestFinished(found)) => Some(found.instance),
        _ => None,
    });
    assert_eq!(finished, Some(planned), "{events:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_report_rolls_the_run_up_by_the_known_namespaces_present_then_the_named_ones() {
    let (dir, api) = project();
    let tagged = "tags: [acme-pii-email]\ntests:\n  - id: listsUsers\n    tags: [owasp-llm07]\n    call: users#list\n";
    std::fs::write(dir.path().join(crate::engine_fixture::TESTS), tagged).unwrap();
    let request = wire::RunRequest { by_tag: vec!["acme-pii".to_owned()], ..wire::RunRequest::default() };
    let (events, _) = parse(&stream_from(api, &request).await);
    let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.as_ref()) else { panic!("{events:?}") };
    let namespaces: Vec<&str> = report.by_tag.iter().map(|rollup| rollup.namespace.as_str()).collect();
    assert_eq!(namespaces, ["owasp", "acme-pii"]);
    let row = &report.by_tag[0].rows[0];
    assert_eq!((row.tag.as_str(), row.title.as_deref(), row.tests), ("owasp-llm07", Some("System Prompt Leakage"), 1));
    let bad = wire::RunRequest { by_tag: vec!["ACME".to_owned()], ..wire::RunRequest::default() };
    let (events, end) = parse(&stream(&bad).await);
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(end["error"]["code"], "invalid_argument", "{end}");
}

#[tokio::test(flavor = "multi_thread")]
async fn sequence_numbers_rise_with_the_plan_beside_the_start_and_the_report_after_the_last() {
    let (events, _) = parse(&stream(&wire::RunRequest::default()).await);
    let seqs: Vec<u64> = events.iter().map(|event| event.seq).collect();
    let [start, plan, .., last, report] = seqs.as_slice() else { panic!("{seqs:?}") };
    assert_eq!((*start, *plan, *report), (1, 1, last + 1), "{seqs:?}");
    assert!(seqs[1..].windows(2).all(|pair| pair[0] < pair[1]), "{seqs:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_selection_that_matches_nothing_ends_the_stream_with_an_invalid_argument() {
    let selection = wire::Selection { ids: vec!["users.crud#listsNobody".into()], ..wire::Selection::default() };
    let request = wire::RunRequest { selection: Some(selection), ..wire::RunRequest::default() };
    let (events, end) = parse(&stream(&request).await);
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(end["error"]["code"], "invalid_argument", "{end}");
}

/// The report of a run of the fixture project.
async fn a_report() -> vc_engine::RunReport {
    let (_dir, api) = project();
    let (_interrupter, interrupts) = vc_engine::interrupts();
    api.engine().run(&vc_engine::RunRequest::default(), interrupts).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missed_notice_takes_the_last_dropped_number_and_the_report_the_one_after_the_highest() {
    let mut feed = WireFeed::default();
    let finished = |seq| {
        RunFeed::Event(Sequenced {
            seq,
            event: Event::RunFinished { status: RunStatus::Passed, totals: Totals::default() },
        })
    };
    let mut sent = Vec::new();
    for item in [
        finished(3),
        RunFeed::Missed { count: 2 },
        RunFeed::Missed { count: 1 },
        finished(7),
        RunFeed::Missed { count: 4 },
        RunFeed::Done(a_report().await),
    ] {
        sent.extend(feed.events(item).into_iter().map(|event| (event.seq, event.kind)));
    }
    let synthetic = |kind: &Option<Kind>| matches!(kind, Some(Kind::Missed(_) | Kind::Report(_)));
    let seqs: Vec<u64> = sent.iter().filter(|(_, kind)| synthetic(kind)).map(|(seq, _)| *seq).collect();
    assert_eq!(seqs, [5, 6, 11, 12], "the last of 4–5, 6 and 8–11 dropped; then the one after 11");
    let real: Vec<u64> = sent.iter().filter(|(_, kind)| !synthetic(kind)).map(|(seq, _)| *seq).collect();
    assert!(seqs.iter().all(|seq| !real.contains(seq)), "no event sent shares a synthetic number: {real:?}");
}

/// The first exchange the feed sends when the fixture's api answers `status` with a large body
/// and the config keeps `history.bodies: <bodies>`.
async fn first_exchange(status: u16, bodies: &str) -> results::Exchange {
    let (dir, api) = project();
    let config = CONFIG.replace("http://127.0.0.1:9", &large_body_server(status));
    std::fs::write(dir.path().join("vibranium.config.yaml"), format!("{config}history:\n  bodies: {bodies}\n"))
        .unwrap();
    let (events, _) = parse(&stream_from(api, &wire::RunRequest::default()).await);
    let exchange = events.iter().find_map(|event| match &event.kind {
        Some(Kind::Exchanged(exchanged)) => exchanged.exchange.clone(),
        _ => None,
    });
    exchange.unwrap_or_else(|| panic!("no exchange: {events:?}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn with_every_body_kept_an_exchange_body_past_the_history_cap_is_cut_and_says_so() {
    let exchange = first_exchange(200, "all").await;
    assert_eq!((exchange.response_body.len(), exchange.body_truncated), (64 * 1024, true));
    assert_eq!(exchange.request_body, b"");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_bodies_kept_the_feed_sends_none() {
    let exchange = first_exchange(500, "none").await;
    let sent = (exchange.status, exchange.response_body.len(), exchange.body_truncated);
    assert_eq!(sent, (Some(500), 0, false), "left empty, as the history stores it");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_failure_bodies_kept_the_feed_sends_none_even_for_a_failing_exchange() {
    let exchange = first_exchange(500, "failed").await;
    let sent = (exchange.status, exchange.response_body.len(), exchange.body_truncated);
    assert_eq!(sent, (Some(500), 0, false), "the stored run holds them once the test has failed");
}

/// The report a run streams last when the fixture's config has `reports: <reports>` and the
/// server was started with `--set reports.dir=<dir>`, a folder the user chose (D327), when it
/// names one; a client's own `reports.dir` stays inside the project (D685).
async fn streamed_report(reports: &str, dir: Option<String>) -> (tempfile::TempDir, wire::RunReport) {
    let (root, _) = project();
    std::fs::write(root.path().join("vibranium.config.yaml"), format!("{CONFIG}reports: {reports}\n")).unwrap();
    let engine = Arc::new(vc_engine::EngineBuilder::for_project(root.path()).unwrap().build().unwrap());
    let sets = dir.map(|dir| format!("reports.dir={dir}")).into_iter().collect();
    let api = Arc::new(EngineApi::new(engine, &tokio::runtime::Handle::current()).layered(Vec::new(), sets));
    let (events, _) = parse(&stream_from(api, &wire::RunRequest::default()).await);
    let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!("{events:?}") };
    (root, report)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_report_names_the_html_file_the_run_wrote_as_text() {
    let (dir, report) = streamed_report("{formats: [ctrf, html]}", None).await;
    let Some(path) = report.html_report.clone() else { panic!("{report:?}") };
    let run = report.run.unwrap();
    let expected: std::path::PathBuf = [".vibranium", "reports", &run.to_string(), "index.html"].iter().collect();
    assert_eq!(std::path::Path::new(&path), expected, "relative to the project root, never where it is");
    assert!(!path.starts_with(['/', '\\']) && path.chars().nth(1) != Some(':'), "no root or drive: {path}");
    assert!(dir.path().join(&path).is_file(), "the run's own index.html, which is there: {path}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_report_names_no_html_file_written_outside_the_project() {
    let out = tempfile::tempdir().unwrap();
    let (_dir, report) = streamed_report("{formats: [html]}", Some(out.path().display().to_string())).await;
    assert_eq!(report.html_report, None, "a path beyond the project is never sent");
    assert!(std::fs::read_dir(out.path()).unwrap().next().is_some(), "the report is still written there");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_report_names_no_html_file_when_the_run_wrote_none() {
    let (_dir, report) = streamed_report("{formats: [ctrf, junit]}", None).await;
    assert_eq!((report.html_report, report.run.is_some()), (None, true), "the other files are not named");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_report_names_no_html_file_written_up_and_out_of_the_project() {
    let out = tempfile::tempdir().unwrap();
    let sibling = out.path().file_name().unwrap().to_string_lossy();
    let (_dir, report) = streamed_report("{formats: [html]}", Some(format!("../{sibling}"))).await;
    assert_eq!(report.html_report, None, "`../` leaves the project, so the path is never sent");
    assert!(std::fs::read_dir(out.path()).unwrap().next().is_some(), "the report is still written there");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_run_streams_every_event_but_leaves_no_history_entry_and_no_report_file() {
    let (root, api) = project();
    std::fs::write(root.path().join("vibranium.config.yaml"), format!("{CONFIG}reports: {{formats: [html]}}\n"))
        .unwrap();
    let (events, end) = parse(&stream_from(api, &wire::RunRequest { record: Some(false), ..Default::default() }).await);
    assert_eq!(end, json!({}));
    assert!(events.iter().any(|event| matches!(event.kind, Some(Kind::TestFinished(_)))), "{events:?}");
    let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!("{events:?}") };
    assert_eq!((report.exit, report.run, report.html_report), (1, None, None));
    let engine = vc_engine::EngineBuilder::for_project(root.path()).unwrap().build().unwrap();
    let history = engine.history(10, &vc_engine::RunFilter::default()).unwrap();
    assert_eq!(history.runs(), [], "a check run is not kept");
    assert!(!root.path().join(".vibranium/reports").exists(), "no report file is written");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_asks_to_be_recorded_or_says_nothing_is_kept_in_the_history() {
    for record in [None, Some(true)] {
        let (_root, api) = project();
        let (events, _) = parse(&stream_from(api, &wire::RunRequest { record, ..Default::default() }).await);
        let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!() };
        assert_eq!(report.run, Some(1), "{record:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_writes_the_report_files_it_asks_for_in_the_folder_it_names() {
    let (root, api) = project();
    let request = wire::RunRequest {
        reports: vec!["junit,html".to_owned()],
        out: "custom".to_owned(),
        single_file: true,
        ..Default::default()
    };
    let (events, _) = parse(&stream_from(api, &request).await);
    let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!("{events:?}") };
    let mut written: Vec<String> = std::fs::read_dir(root.path().join("custom"))
        .unwrap()
        .filter_map(|entry| entry.unwrap().path().extension().map(|found| found.to_string_lossy().into_owned()))
        .collect();
    written.sort();
    assert_eq!(written, ["html", "xml"], "the formats asked for, the HTML as one self-contained file");
    let Some(path) = report.html_report else { panic!("the HTML file is inside the project") };
    assert!(path.starts_with("custom/"), "{path}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_strict_run_fails_on_an_allowed_failure() {
    for (strict, exit) in [(false, 0), (true, 1)] {
        let (root, api) = project();
        let tests = format!("allowFailure: tolerated\n{}", crate::engine_fixture::CRUD);
        std::fs::write(root.path().join(crate::engine_fixture::TESTS), tests).unwrap();
        let (events, _) = parse(&stream_from(api, &wire::RunRequest { strict, ..Default::default() }).await);
        let Some(Kind::Report(report)) = events.last().and_then(|event| event.kind.clone()) else { panic!() };
        assert_eq!(report.exit, exit, "strict: {strict}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_asks_for_an_unknown_report_format_ends_with_an_error() {
    let request = wire::RunRequest { reports: vec!["pdf".to_owned()], ..Default::default() };
    let (events, end) = parse(&stream(&request).await);
    assert!(events.iter().all(|event| !matches!(event.kind, Some(Kind::Report(_)))), "{events:?}");
    assert!(end["error"]["message"].as_str().is_some_and(|message| message.contains("pdf")), "{end}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_out_leaves_the_project_is_refused_before_it_starts() {
    let outside = tempfile::tempdir().unwrap();
    let absolute = outside.path().to_string_lossy().into_owned();
    for out in [absolute.as_str(), "../elsewhere", "reports/../../elsewhere", "linked", "linked/ci"] {
        let (root, api) = project();
        std::os::unix::fs::symlink(outside.path(), root.path().join("linked")).unwrap();
        let request = wire::RunRequest { out: out.to_owned(), ..Default::default() };
        let (events, end) = parse(&stream_from(api, &request).await);
        assert_eq!(events, [], "{out}: nothing ran");
        assert_eq!(end["error"]["code"], "invalid_argument", "{out}: {end}");
        let message = end["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("V5132"), "{out}: {message}");
        assert!(!message.contains(&absolute), "{out}: the path is not echoed");
        let engine = vc_engine::EngineBuilder::for_project(root.path()).unwrap().build().unwrap();
        assert_eq!(engine.history(10, &vc_engine::RunFilter::default()).unwrap().runs(), [], "{out}");
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0, "nothing is written outside");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_reports_dir_set_leaves_the_project_is_refused_before_it_takes_its_handle() {
    let outside = tempfile::tempdir().unwrap();
    let absolute = outside.path().to_string_lossy().into_owned();
    for dir in [absolute.as_str(), "../elsewhere", "reports/../..", "linked", "linked/ci"] {
        let (root, api) = project();
        std::os::unix::fs::symlink(outside.path(), root.path().join("linked")).unwrap();
        let sets = vec!["defaults.concurrency=1".to_owned(), format!("reports.dir={dir}")];
        let request = wire::RunRequest { sets, handle: "../not-a-name".to_owned(), ..Default::default() };
        let (events, end) = parse(&stream_from(api, &request).await);
        assert_eq!(events, [], "{dir}: nothing ran");
        assert_eq!(end["error"]["code"], "invalid_argument", "{dir}: {end}");
        let message = end["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("V5132"), "{dir}: refused before the handle is read: {message}");
        assert!(!message.contains(&absolute), "{dir}: the path is not echoed");
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0, "nothing is written outside");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_web_ui_run_refuses_a_program_handle() {
    let body = stream(&wire::RunRequest { program: "p1".to_owned(), ..wire::RunRequest::default() }).await;
    let (events, end) = parse(&body);
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(end["error"]["code"], "failed_precondition", "{end}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_matrix_test_streams_its_cells_and_its_summary_and_the_report_carries_it() {
    let (dir, api) = project();
    let matrix = "tests:\n  - id: listsUsers\n    call: users#list\n    matrix: {mood: [calm, terse]}\n";
    std::fs::write(dir.path().join(crate::engine_fixture::TESTS), matrix).unwrap();
    let (events, _) = parse(&stream_from(api, &wire::RunRequest::default()).await);
    let kinds: Vec<&Kind> = events.iter().filter_map(|event| event.kind.as_ref()).collect();
    let cells = |kind: &&Kind| if let Kind::RunPlanned(plan) = kind { Some(plan.instances.clone()) } else { None };
    let planned: Vec<Option<u32>> = kinds.iter().find_map(cells).unwrap().iter().map(|i| i.cell).collect();
    assert_eq!(planned, [Some(0), Some(1)]);
    let tested = |kind: &&Kind| if let Kind::TestFinished(found) = kind { found.test.clone() } else { None };
    let tested: Vec<Option<u32>> = kinds.iter().filter_map(tested).map(|test| test.cell).collect();
    assert_eq!(tested.len(), 2);
    assert!(tested.contains(&Some(0)) && tested.contains(&Some(1)), "{tested:?}");
    let summary = kinds
        .iter()
        .find_map(|kind| if let Kind::SummaryFinished(found) = kind { found.summary.clone() } else { None });
    let summary = summary.unwrap();
    assert_eq!((summary.test.as_str(), summary.planned, summary.ran), ("users.crud#listsUsers", 2, 2));
    assert_eq!((summary.total, summary.picked, summary.narrowed), (2, false, false), "a whole run (D1347)");
    let labels: Vec<&str> = summary.cells.iter().map(|cell| cell.label.as_str()).collect();
    assert_eq!(labels, ["mood=calm", "mood=terse"]);
    let Some(Kind::Report(report)) = kinds.last() else { panic!("{kinds:?}") };
    assert_eq!(report.summaries.len(), 1, "the report carries the summary (D1323)");
}
