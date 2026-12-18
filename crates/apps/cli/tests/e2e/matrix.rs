//! A test's `matrix` (D1314–D1316): one instance per cell, crossed with the rows, each binding
//! its cell's values as vars; labelled by the cell; narrowed by `--var` on a matrix var.

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, SCRIPTED, events, of_kind, said};

/// `answers` sends its cell's values to the echo api and expects them back.
const MODELS: (&str, &str) = (
    "services/scripted/models.test.yaml",
    "tests:\n  - id: answers\n    call: scripted#echo\n\
     \x20   matrix:\n      model: [o3, gpt-6]\n      temperature: [0, 0.5]\n\
     \x20   body: {model: '${var.model}', temperature: '${var.temperature}'}\n\
     \x20   expect:\n      body:\n        match:\n          body: {model: '${var.model}', temperature: '${var.temperature}'}\n",
);

/// The label of every finished test of a `--reporter json` run, sorted.
fn labels(stdout: &[u8]) -> Vec<String> {
    let all = events(stdout);
    let finished = of_kind(&all, "testFinished");
    let mut labels: Vec<String> =
        finished.iter().map(|event| event["label"].as_str().unwrap_or_default().to_owned()).collect();
    labels.sort();
    labels
}

#[tokio::test(flavor = "multi_thread")]
async fn each_cell_runs_with_its_values_and_is_labelled_by_them() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, SCRIPTED, MODELS]);
    let run = project.run(&server.base_url(), &["--reporter", "json"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let expected = [
        "scripted.models#answers [model=gpt-6 · temperature=0.5]",
        "scripted.models#answers [model=gpt-6 · temperature=0]",
        "scripted.models#answers [model=o3 · temperature=0.5]",
        "scripted.models#answers [model=o3 · temperature=0]",
    ];
    assert_eq!(labels(&run.stdout), expected, "{}", said(&run));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_var_on_a_matrix_var_runs_only_its_cells() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, SCRIPTED, MODELS]);
    let run = project.run(&server.base_url(), &["--reporter", "json", "--var", "model=gpt-6"]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let expected = [
        "scripted.models#answers [model=gpt-6 · temperature=0.5]",
        "scripted.models#answers [model=gpt-6 · temperature=0]",
    ];
    assert_eq!(labels(&run.stdout), expected, "{}", said(&run));
}

#[test]
fn a_var_no_cell_has_is_refused_naming_the_cells() {
    let project = Project::new(&[CONFIG, SCRIPTED, MODELS]);
    let refused = project.vc(&["run", "--var", "model=claude"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    let text = said(&refused);
    assert!(text.contains("no cell of `scripted.models#answers` has model=claude"), "{text}");
    assert!(text.contains("the cells are model=o3 · temperature=0, model=o3 · temperature=0.5"), "{text}");
}

#[test]
fn the_plan_lists_each_cell() {
    let project = Project::new(&[CONFIG, SCRIPTED, MODELS]);
    let planned = project.vc(&["plan"]).output().unwrap();
    let tree = String::from_utf8_lossy(&planned.stdout);
    assert!(tree.contains("  scripted.models#answers [model=o3 · temperature=0]\n"), "{tree}");
    assert!(tree.contains("  scripted.models#answers [model=gpt-6 · temperature=0.5]\n"), "{tree}");
    assert!(tree.contains("1 test (4 instances) in 1 file"), "{tree}");
}

/// `sendsTheTemperature` sends its cell's number and expects a number back.
const TEMPERATURES: (&str, &str) = (
    "services/scripted/temperatures.test.yaml",
    "tests:\n  - id: sendsTheTemperature\n    call: scripted#echo\n    matrix:\n      temperature: [0, 0.5]\n\
     \x20   body: {t: '${var.temperature}'}\n    expect:\n      body:\n        match: {body.t: {$type: number}}\n",
);

/// Narrowing by `--var` runs the cells whose value has that text, and `${var.<name>}` then reads
/// the `--var` text, as `--var` does at every level (D871, D1334): a number cell sends a string.
#[tokio::test(flavor = "multi_thread")]
async fn a_var_narrowing_a_number_cell_sends_its_own_text() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, SCRIPTED, TEMPERATURES]);
    let whole = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(whole.status.code(), Some(0), "each cell sends its number: {}", said(&whole));
    let narrowed = project.run(&server.base_url(), &["--var", "temperature=0.5"]).output().unwrap();
    assert_eq!(narrowed.status.code(), Some(1), "{}", said(&narrowed));
    let shown = said(&narrowed);
    assert!(shown.contains("[temperature=0.5]") && !shown.contains("[temperature=0]"), "{shown}");
    assert!(shown.contains("expected {\"$type\":\"number\"}, got \"0.5\""), "{shown}");
}

#[test]
fn examples_that_read_a_matrix_var_are_refused_by_check() {
    let rows = (
        "services/scripted/rows.test.yaml",
        "tests:\n  - id: listsByMood\n    call: scripted#echo\n    matrix: {mood: [calm]}\n    examples: ${var.mood}\n",
    );
    let project = Project::new(&[CONFIG, SCRIPTED, rows]);
    let checked = project.vc(&["check"]).output().unwrap();
    assert_eq!(checked.status.code(), Some(2), "{}", said(&checked));
    let shown = said(&checked);
    assert!(shown.contains("error[V2105]: `examples` reads `var.mood`, which has no value before the run"), "{shown}");
    assert!(shown.contains("`var.mood` needs its matrix cell, which is bound only after the rows are read"), "{shown}");
}
