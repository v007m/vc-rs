//! `vc guide --list` prints the lessons with the one in progress marked, as text or JSON, with
//! no terminal; the tutor itself needs one, and under a pipe it says so and writes nothing.

use serde_json::Value;

use crate::{Project, said};

/// The lessons the guide ships, as `--list --json` names them.
const LESSONS: [&str; 10] =
    ["first-test", "matchers", "chaining", "vars", "data-driven", "lifecycle", "auth", "contract", "break-fix", "load"];

#[test]
fn list_prints_each_lesson_and_writes_nothing() {
    let project = Project::new(&[]);
    let output = project.vc(&["guide", "--list"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(LESSONS.iter().all(|id| text.contains(id)), "{text}");
    assert!(!text.contains('▸') && !text.contains("in progress"), "nothing is in progress yet: {text}");
    assert!(!project.path().join("vc-guide").exists(), "--list writes no project");
}

#[test]
fn list_json_marks_the_lesson_in_progress() {
    let project = Project::new(&[("vc-guide/.vibranium/guide.json", "{\"lesson\":\"matchers\",\"step\":2}\n")]);
    let output = project.vc(&["guide", "--list", "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    let ids: Vec<&str> = json["lessons"].as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids, LESSONS);
    assert_eq!(json["lessons"][1]["current"], true);
    assert_eq!(json["lessons"][0]["current"], false);
    assert_eq!(
        json["progress"],
        serde_json::json!({"lesson": "matchers", "step": 2}),
        "guide.json and --json both count steps from 1"
    );
    let text = project.vc(&["guide", "--list"]).output().unwrap();
    assert!(String::from_utf8_lossy(&text.stdout).contains("▸  2  matchers"), "{}", said(&text));
}

#[test]
fn without_a_terminal_it_exits_2_says_why_and_writes_nothing() {
    let project = Project::new(&[]);
    let output = project.vc(&["guide"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("vc guide needs a terminal"), "{}", said(&output));
    assert!(said(&output).contains("vc guide --list"), "{}", said(&output));
    assert!(!project.path().join("vc-guide").exists());
    let json_alone = project.vc(&["guide", "--json"]).output().unwrap();
    assert_eq!(json_alone.status.code(), Some(2), "--json needs --list: {}", said(&json_alone));
}
