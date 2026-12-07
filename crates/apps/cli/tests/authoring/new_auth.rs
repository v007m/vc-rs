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

/// Runs `vc new auth` with `args` (and `--json`): its exit code, JSON and what it said.
fn new_auth(project: &Project, args: &[&str]) -> (Option<i32>, serde_json::Value, String) {
    let mut all = vec!["new", "auth", "partner", "--json"];
    all.extend_from_slice(args);
    let output = project.vc(&all).write_stdin("").timeout(Duration::from_secs(20)).output().unwrap();
    let json = serde_json::from_slice(&output.stdout).unwrap_or(serde_json::Value::Null);
    (output.status.code(), json, said(&output))
}

#[test]
fn the_help_example_writes_clean() {
    let help = Project::new(&[CONFIG]).vc(&["new", "auth", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&help.stdout).into_owned();
    assert!(text.contains("--field username=ada") && !text.contains("${var.user}"), "{text}");
    let project = Project::new(&[CONFIG]);
    let (code, _, said) = new_auth(&project, &["--type", "basic", "--field", "username=ada"]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn a_jwt_bearer_lists_claims_iss_and_takes_it_as_a_dotted_key() {
    let project = Project::new(&[CONFIG]);
    let (code, json, said) = new_auth(&project, &["--type", "oauth2JwtBearer"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(json["missing"], serde_json::json!(["tokenUrl", "alg", "claims.iss"]), "{json}");
    let project = Project::new(&[CONFIG]);
    let given = ["--type", "oauth2JwtBearer", "--field", "claims.iss=me"];
    let (code, json, said) = new_auth(&project, &given);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(json["missing"], serde_json::json!(["tokenUrl", "alg"]), "{json}");
    assert!(project.read(CONFIG.0).contains("claims:\n      iss: me"), "{}", project.read(CONFIG.0));
}

#[test]
fn a_flow_note_does_not_suggest_a_field_it_cannot_take() {
    let project = Project::new(&[CONFIG]);
    let (code, json, said) = new_auth(&project, &["--type", "flow"]);
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(json["missing"], serde_json::json!(["requests"]), "{json}");
    assert!(said.contains("`requests` is not set: add it by hand") && !said.contains("--field requests"), "{said}");
}

#[test]
fn a_value_naming_a_cert_the_project_lacks_is_written_and_listed() {
    let project = Project::new(&[CONFIG]);
    let (code, _, said) = new_auth(&project, &["--type", "mtls", "--field", "clientCert=partnerCert"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(project.read(CONFIG.0).contains("clientCert: partnerCert"));
    assert!(said.contains("`vc check` will report V2002"), "{said}");
}
