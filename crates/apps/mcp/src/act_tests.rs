use std::fs;

use serde_json::json;
use vc_engine::EngineError;

use super::{CallApi, RunTests, WriteDefinition};
use crate::McpError;
use crate::fixture::{CRUD, args, cx, project};
use crate::tools::Tool;

fn refused(result: Result<serde_json::Value, McpError>) -> String {
    match result {
        Err(McpError::Engine(EngineError::Refused { reason, .. })) => reason,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn run_tests_runs_the_selection_and_returns_each_test() {
    let (_dir, engine) = project();
    let cx = cx(&engine, "dev");
    let ran = RunTests.call(&cx, &args(json!({"tags": [], "grep": "every"}))).await.unwrap();
    assert_eq!(ran["exit"], 1);
    assert_eq!(ran["tests"][0]["id"], "users.crud#listsUsers");
    assert_eq!(ran["tests"][0]["status"], "failed");
    assert!(ran["seed"].is_u64());
    assert_eq!(ran["byTag"], json!([]), "no test has a tag of a known namespace");
}

#[tokio::test]
async fn run_tests_rolls_the_run_up_by_each_named_namespace() {
    let (_dir, engine) = project();
    let ran = RunTests.call(&cx(&engine, "dev"), &args(json!({"byTag": ["acme-pii"]}))).await.unwrap();
    assert_eq!(ran["byTag"], json!([{"namespace": "acme-pii", "rows": []}]));
    let bad = RunTests.call(&cx(&engine, "dev"), &args(json!({"byTag": ["ACME"]}))).await.unwrap_err();
    assert!(bad.to_string().contains("`ACME` is not a tag namespace"), "{bad}");
}

#[tokio::test]
async fn acting_tools_follow_the_profiles_agent_rules() {
    let (dir, engine) = project();
    let bare = cx(&engine, "bare");
    assert_eq!(refused(RunTests.call(&bare, &args(json!({}))).await), "bare: agents.run is deny");
    let call = args(json!({"api": "users#create", "vars": {"name": "Ada"}}));
    assert!(refused(CallApi.call(&cx(&engine, "dev"), &call).await).contains("agents.call.change"));
    let write = args(json!({"path": "services/users/crud.test.yaml", "text": CRUD}));
    assert!(refused(WriteDefinition.call(&bare, &write).await).contains("agents.write"));
    assert_eq!(fs::read_to_string(dir.path().join("services/users/crud.test.yaml")).unwrap(), CRUD);
}

#[tokio::test]
async fn call_api_sends_an_allowed_api() {
    let (_dir, engine) = project();
    let called = CallApi.call(&cx(&engine, "dev"), &args(json!({"api": "users#list", "keep": true}))).await.unwrap();
    assert_eq!(called["exit"], 1, "{called}");
    assert!(called["text"].is_string());
}

#[test]
fn a_call_leaves_what_it_made_on_cleanup_false_and_on_the_old_keep_true() {
    let leaves = |given: serde_json::Value| super::leaves(&args(given)).unwrap();
    assert!(!leaves(json!({})) && !leaves(json!({"cleanup": true})));
    assert!(leaves(json!({"cleanup": false})) && leaves(json!({"keep": true})));
    assert!(!leaves(json!({"keep": false})));
}

#[tokio::test]
async fn write_definition_writes_a_file_that_compiles() {
    let (dir, engine) = project();
    let text = "tests:\n  - id: createsUser\n    call: users#create\n";
    let path = "services/users/create.test.yaml";
    let written = WriteDefinition.call(&cx(&engine, "dev"), &args(json!({"path": path, "text": text}))).await.unwrap();
    assert_eq!(written, json!({"written": [path], "titles": [format!("Create {path}")]}));
    assert_eq!(fs::read_to_string(dir.path().join(path)).unwrap(), text);
    let missing = WriteDefinition.call(&cx(&engine, "dev"), &args(json!({"path": path}))).await;
    assert_eq!(missing.unwrap_err().to_string(), "argument `text`: is required");
}

/// A refusal's help names the tool an agent uses, not the CLI command (D1633).
#[tokio::test]
async fn a_refusal_names_the_tool_not_the_cli_command() {
    let (_dir, engine) = project();
    let error = RunTests.call(&cx(&engine, "dev"), &args(json!({"tags": ["zzz-none"]}))).await.unwrap_err();
    let refusal = error.refusal(false);
    assert_eq!(refusal["help"], "`list_definitions` lists the tests and their tags", "{refusal}");
}

/// A `--var` hint becomes the `vars` argument only for a tool that takes `vars`; any other
/// tool's refusal drops it, since no argument of that tool can follow it.
#[test]
fn a_var_hint_names_vars_only_for_a_tool_that_takes_them() {
    let help = Some("write it as `--var userId=7`".to_owned());
    let error = McpError::Engine(EngineError::Setting { origin: "--var".into(), reason: "bad".into(), help });
    assert_eq!(error.refusal(true)["help"], "write it as `vars: {\"userId\": …}`");
    assert_eq!(error.refusal(false)["help"], serde_json::Value::Null);
}
