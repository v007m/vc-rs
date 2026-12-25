//! The start a run's feed names comes from the engine's clock, which capture mode (#187) steps.

use std::sync::Arc;

use vc_contracts::engine::v1 as wire;
use vc_contracts::engine::v1::run_event::Kind;
use vc_engine::{Capture, EngineBuilder};

use super::tests::{parse, stream_from};
use crate::EngineApi;
use crate::engine_fixture::project;

#[tokio::test(flavor = "multi_thread")]
async fn a_run_starts_by_the_engines_clock() {
    let (dir, _) = project();
    let start = Capture::DEFAULT_START_MS;
    let engine = EngineBuilder::for_project(dir.path()).unwrap().capture(Capture::at(start)).build().unwrap();
    let api = Arc::new(EngineApi::new(Arc::new(engine), &tokio::runtime::Handle::current()));
    let (events, _) = parse(&stream_from(api, &wire::RunRequest::default()).await);
    let started = |event: &wire::RunEvent| match &event.kind {
        Some(Kind::RunStarted(started)) => Some(started.started_ms),
        _ => None,
    };
    let started = events.iter().find_map(started);
    assert!(started.is_some_and(|ms| (start..start + 1_000).contains(&ms)), "{started:?}");
}
