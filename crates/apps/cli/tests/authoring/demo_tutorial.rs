//! The story tutorial's finished project (`site/src/tutorial`), on the real `vc demo`: it checks
//! clean, every test in it passes (one ends flaky and one is allowed to fail, by design), its load
//! scenario holds its thresholds, and its `OpenAPI` snapshot has not drifted from the demo's spec.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::demo_routes::{Demo, run};
use crate::{Project, checks_clean, said};

/// The finished project, as the tutorial's last chapter leaves it.
const TUTORIAL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../site/src/tutorial");

/// The address the tutorial's files call; the demo under test answers on another port.
const TUTORIAL_HOST: &str = "localhost:7421";

/// Test instances in the project, so a dropped test fails here: 36 pass, `passesOnSecondTry` ends
/// flaky and `failsFastOnSlowEndpoint` is allowed to fail.
const INSTANCES: usize = 38;

/// The tutorial's files, by path, with `host` in place of the demo's own address when given.
fn files(host: Option<&str>) -> BTreeMap<String, String> {
    let mut files = vc_testkit::read_folder(Path::new(TUTORIAL)).unwrap();
    if let Some(host) = host {
        for text in files.values_mut() {
            *text = text.replace(TUTORIAL_HOST, host);
        }
    }
    files
}

/// The tutorial as a project, calling `demo` when given, with the demo's client secret in `.env`.
pub fn project(demo: Option<&Demo>) -> Project {
    let host = demo.map(|demo| format!("127.0.0.1:{}", demo.port));
    let files = files(host.as_deref());
    let pairs: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    let project = Project::new(&pairs);
    project.write(".env", "DEMO_CLIENT_SECRET=vc-secret\n");
    project
}

/// The IDs of the finished tests that ended with `status`.
fn named<'a>(finished: &'a [Value], status: &str) -> Vec<&'a str> {
    let with_status = finished.iter().filter(|test| test["status"] == status);
    with_status.filter_map(|test| test["test"].as_str()).collect()
}

#[test]
fn the_tutorial_project_checks_clean() {
    checks_clean(&project(None));
}

#[test]
fn the_tutorial_project_passes_against_the_demo() {
    let demo = Demo::start();
    let (code, finished) = run(&project(Some(&demo)));
    assert_eq!(code, Some(0), "{finished:#?}");
    assert_eq!(finished.len(), INSTANCES, "{finished:#?}");
    assert_eq!(named(&finished, "passed").len(), INSTANCES - 2, "{finished:#?}");
    assert_eq!(named(&finished, "flaky"), ["jobs.async#passesOnSecondTry"], "{finished:#?}");
    assert_eq!(named(&finished, "allowedFailure"), ["jobs.async#failsFastOnSlowEndpoint"], "{finished:#?}");
}

#[test]
fn the_tutorial_load_scenario_holds_its_thresholds() {
    let demo = Demo::start();
    let project = project(Some(&demo));
    let scenario = std::fs::read_to_string(project.path().join("load/smoke.load.yaml")).unwrap();
    let short = scenario.replace("duration: 4s", "duration: 1s").replace("duration: 2s", "duration: 1s");
    assert_ne!(short, scenario, "the stages are shortened for the test");
    project.write("load/smoke.load.yaml", &short);
    let output = project.vc(&["load", "smoke"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("0 errors"), "{}", said(&output));
}

#[test]
fn the_tutorial_spec_has_not_drifted() {
    let demo = Demo::start();
    let output = project(Some(&demo)).vc(&["sync", "--check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[test]
fn the_tutorial_graphql_schema_is_the_one_the_demo_serves() {
    let served = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../demo/specs/schema.graphql")).unwrap();
    assert_eq!(files(None)["services/accounts/schema.graphql"], served);
}
