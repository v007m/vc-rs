//! A project written in JSON runs like a YAML one (D18): `vibranium.config.json`, `*.api.json` and
//! `*.test.json` are found, compiled and run, and a YAML and a JSON file with one ID are refused.

use vc_mock_server::MockServer;

use crate::{Project, said};

const CONFIG_JSON: (&str, &str) = (
    "vibranium.config.json",
    r#"{"$schema": "https://v007m.github.io/vc-rs/schema/config.schema.json", "syntaxVersion": 2,
        "profiles": [{"id": "dev", "default": true}], "vars": {"baseUrl": "http://x"}}"#,
);
const USERS_JSON: (&str, &str) =
    ("services/users/users.api.json", r#"{"baseUrl": "${var.baseUrl}", "apis": [{"id": "list", "path": "/users"}]}"#);
const CRUD_JSON: (&str, &str) = (
    "services/users/crud.test.json",
    r#"{"tests": [{"id": "listsUsers", "call": "users#list", "expect": {"status": 200}}]}"#,
);

#[tokio::test(flavor = "multi_thread")]
async fn a_json_test_calls_a_json_api() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG_JSON, USERS_JSON, CRUD_JSON]);
    let output = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("users.crud#listsUsers"), "{}", said(&output));
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count("GET /users"), 1, "{stats:?}");
}

#[test]
fn a_json_and_a_yaml_file_with_one_file_id_are_refused() {
    let yaml = ("services/users/crud.test.yaml", "tests:\n  - id: listsUsers\n    call: users#list\n");
    let project = Project::new(&[CONFIG_JSON, USERS_JSON, CRUD_JSON, yaml]);
    let output = project.vc(&["check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("two files have the ID `users.crud`"), "{}", said(&output));
}

#[test]
fn a_yaml_and_a_json_config_are_refused() {
    let project = Project::new(&[crate::CONFIG, CONFIG_JSON]);
    let output = project.vc(&["check"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("the project has two config files"), "{}", said(&output));
}
