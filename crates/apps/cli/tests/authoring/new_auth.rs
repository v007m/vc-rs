//! `vc new auth` says which keys it left for the author, and takes them from `--field` (D961).

use std::time::Duration;

use crate::{CONFIG, Project, said};

#[test]
fn new_auth_json_lists_missing() {
    let project = Project::new(&[CONFIG]);
    let mut vc = project.vc(&["new", "auth", "myBasic", "--type", "basic", "--json"]);
    let output = vc.write_stdin("").timeout(Duration::from_secs(20)).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e}: {}", said(&output)));
    assert_eq!(json["missing"], serde_json::json!(["username"]), "{json}");
    let note = "`username` is not set: add it, or run again with `--field username=…`";
    assert!(String::from_utf8_lossy(&output.stderr).contains(note), "{}", said(&output));
}

#[test]
fn new_auth_field_writes_the_key_and_leaves_nothing_missing() {
    let project = Project::new(&[CONFIG]);
    let args = ["new", "auth", "myBasic", "--type", "basic", "--json", "--field", "username=ann"];
    let output = project.vc(&args).write_stdin("").timeout(Duration::from_secs(20)).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["missing"], serde_json::json!([]), "{json}");
    assert!(project.read(CONFIG.0).contains("username: ann"));
    let bad = project.vc(&["new", "auth", "other", "--type", "basic", "--field", "username"]).output().unwrap();
    assert_eq!(bad.status.code(), Some(2), "{}", said(&bad));
    assert!(said(&bad).contains("`--field` takes `key=value`"), "{}", said(&bad));
}
