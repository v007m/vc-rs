//! A failed `beforeAll` or `beforeRun` action fails the run and the summary names it, even when
//! no test needed what it did (D971); the JSON summary lists it too.
#![cfg(unix)]

use crate::{CONFIG, Project, said};

const TEST: &str = "tests:\n  - id: runsShell\n    steps:\n      - command: 'true'\n";

#[test]
fn a_failed_before_all_fails_the_run() {
    let file = format!("beforeAll:\n  - id: seed\n    command: exit 1\n{TEST}");
    let project = Project::new(&[CONFIG, ("services/tools/shell.test.yaml", &file)]);
    let output = project.vc(&["run"]).assert().code(1).get_output().clone();
    assert!(said(&output).contains("setup failed: beforeAll in tools.shell"), "{}", said(&output));
}

#[test]
fn a_failed_before_run_fails_the_run_and_the_json_summary_lists_it() {
    let config = format!("{}beforeRun:\n  - id: warm\n    command: exit 1\n", CONFIG.1);
    let project = Project::new(&[("vibranium.config.yaml", &config), ("services/tools/shell.test.yaml", TEST)]);
    let output = project.vc(&["run"]).assert().code(1).get_output().clone();
    assert!(said(&output).contains("setup failed: beforeRun"), "{}", said(&output));
    let json = project.vc(&["run", "--reporter", "json"]).assert().code(1).get_output().clone();
    let last = String::from_utf8_lossy(&json.stdout).lines().last().unwrap_or_default().to_owned();
    let summary: serde_json::Value = serde_json::from_str(&last).unwrap();
    assert_eq!(summary["setupFailures"][0]["block"], "beforeRun", "{summary}");
}

#[test]
fn a_setup_that_passes_is_not_named() {
    let file = format!("beforeAll:\n  - id: seed\n    command: 'true'\n{TEST}");
    let project = Project::new(&[CONFIG, ("services/tools/shell.test.yaml", &file)]);
    let output = project.vc(&["run"]).assert().code(0).get_output().clone();
    assert!(!said(&output).contains("setup failed"), "{}", said(&output));
}
