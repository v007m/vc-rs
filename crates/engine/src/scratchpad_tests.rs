//! The Scratch Pad (D1681–D1683): an engine rooted at a vc-managed folder that works as the
//! Client's project, records history there, and is never set up as a project.

use std::sync::Arc;

use vc_testkit::{FakeTransport, FakeVcs, MemoryCompileCache, MemoryEnvironment, status};

use crate::{AdhocCall, CallRequest, Engine, EngineBuilder, EngineError, InitChoices};

fn pad(data: &std::path::Path) -> Engine {
    EngineBuilder::scratchpad_at(data)
        .unwrap()
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .vcs(Arc::new(FakeVcs::default()))
        .transport(Arc::new(FakeTransport::new(|_, _| Ok(status(200)))))
        .build()
        .unwrap()
}

#[test]
fn the_scratchpad_is_a_configured_root_marked_as_such() {
    let data = tempfile::tempdir().unwrap();
    let engine = pad(data.path());
    assert!(engine.is_scratchpad());
    assert_eq!(engine.root(), data.path().join("scratchpad"));
    let info = engine.project_info().unwrap();
    assert!(info.configured && info.scratchpad, "{info:?}");
    assert_eq!((info.name.as_str(), info.profiles.as_slice()), ("Scratch Pad", ["local".to_owned()].as_slice()));
    assert_eq!(info.defaults, ["local"]);
}

#[test]
fn a_project_is_not_the_scratchpad() {
    let engine = crate::sample::builder(FakeVcs::default()).build().unwrap();
    assert!(!engine.is_scratchpad());
    assert!(!engine.project_info().unwrap().scratchpad);
}

#[tokio::test]
async fn a_call_in_the_scratchpad_keeps_its_history_there() {
    let data = tempfile::tempdir().unwrap();
    let engine = pad(data.path());
    let call = AdhocCall { method: "GET".into(), url: "http://127.0.0.1:4010/users".into(), ..AdhocCall::default() };
    let outcome = engine.call(&CallRequest { adhoc: Some(call), ..CallRequest::default() }).await.unwrap();
    assert_eq!(outcome.exit, 0);
    assert!(data.path().join("scratchpad/.vibranium/history.db").is_file());
    let runs = engine.history(10, &vc_interfaces::RunFilter::default()).unwrap();
    assert_eq!(runs.runs().len(), 1);
}

#[test]
fn init_and_demo_are_refused_in_the_scratchpad() {
    let data = tempfile::tempdir().unwrap();
    let engine = pad(data.path());
    let refused = |result: Result<(), EngineError>| match result {
        Err(EngineError::Setting { origin, help, .. }) => {
            assert_eq!(origin, "Scratch Pad");
            assert!(help.is_some_and(|help| help.contains("--project")));
        }
        other => panic!("{other:?}"),
    };
    refused(engine.init(true).map(drop));
    refused(engine.client_init(&InitChoices::default(), None).map(drop));
    refused(engine.client_demo(None).map(drop));
}
