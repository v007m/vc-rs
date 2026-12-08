//! `vc check --fix` on JSON files (D18): it applies only fixes that replace one piece of text,
//! and leaves the rest as help, since a deleted line can leave a JSON file broken. A fix that
//! writes text which is not a JSON value gets it written as a JSON string.

use std::path::PathBuf;
use std::sync::Arc;

use vc_engine::{CheckRequest, Engine, EngineBuilder};
use vc_model::Date;
use vc_testkit::{FixedClock, MemoryCompileCache, MemorySources};

const CONFIG: &str = r#"{"syntaxVersion": 2, "profiles": [{"id": "dev", "default": true}]}"#;
const API: &str = r#"{"apis": [{"id": "get", "path": "/users/1"}]}"#;

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

fn engine(files: &[(&str, &str)]) -> Outcome<Engine> {
    let owned: Vec<(&str, &[u8])> = files.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let today = Date::parse("2026-11-03").ok_or("not a date")?;
    Ok(EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(&owned)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .clock(Arc::new(FixedClock(today)))
        .build()?)
}

/// The paths `fix` changes and their text after.
type Fixed = (Vec<String>, Vec<String>);

/// What `fix` changes in `tests` (a test file `services/users/crud.test.<extension>`).
fn fixed(extension: &str, tests: &str) -> Outcome<Fixed> {
    let tests_path = format!("services/users/crud.test.{extension}");
    let config =
        if extension == "json" { CONFIG } else { "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n" };
    let config_path = format!("vibranium.config.{extension}");
    let api_path = format!("services/users/users.api.{extension}");
    let api = if extension == "json" { API } else { "apis:\n  - id: get\n    path: /users/1\n" };
    let engine = engine(&[(&config_path, config), (&api_path, api), (&tests_path, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    let after = report.changes.files.iter().map(|file| file.after.clone()).collect();
    Ok((report.changes.files.iter().map(|file| file.path.clone()).collect(), after))
}

const EXPIRED_JSON: &str = "{\n  \"tests\": [\n    {\n      \"id\": \"getsUser\",\n      \"call\": \"users#get\",\n      \"skip\": {\"reason\": \"flaky\", \"until\": \"2026-01-31\"}\n    }\n  ]\n}\n";
const EXPIRED_YAML: &str =
    "tests:\n  - id: getsUser\n    call: users#get\n    skip:\n      reason: flaky\n      until: 2026-01-31\n";

#[test]
fn a_fix_that_deletes_lines_is_applied_to_yaml_but_not_to_json() -> Outcome<()> {
    let (paths, after) = fixed("yaml", EXPIRED_YAML)?;
    assert_eq!(paths, ["services/users/crud.test.yaml"]);
    assert!(!after[0].contains("skip"), "{}", after[0]);
    let (paths, after) = fixed("json", EXPIRED_JSON)?;
    assert!(paths.is_empty() && after.is_empty(), "a JSON file is left alone: {paths:?}");
    Ok(())
}

#[test]
fn a_fix_that_replaces_one_value_is_applied_to_json_as_json() -> Outcome<()> {
    let tests = r#"{"tests": [{"id": "getsUser", "call": "users#get", "repeat": "3"}]}"#;
    let (paths, after) = fixed("json", tests)?;
    assert_eq!(paths, ["services/users/crud.test.json"]);
    assert_eq!(after[0], r#"{"tests": [{"id": "getsUser", "call": "users#get", "repeat": 3}]}"#);
    Ok(())
}

#[test]
fn a_pipe_rename_inside_a_json_string_applies() -> Outcome<()> {
    let tests = r#"{"tests": [{"id": "getsUser", "call": "users#get", "vars": {"x": "1", "a": "${var.x | json}"}}]}"#;
    let (paths, after) = fixed("json", tests)?;
    assert_eq!(paths, ["services/users/crud.test.json"]);
    assert!(after[0].contains(r#""${var.x | fromJson}""#), "{}", after[0]);
    Ok(())
}

#[test]
fn a_non_token_json_fix_is_shown_as_help() -> Outcome<()> {
    let tests = r#"{"tests": [{"id": "getsUser", "call": "users#get", "repeat": "3"}]}"#;
    let config =
        r#"{"syntaxVersion": 2, "profiles": [{"id": "dev", "default": true}], "defaults": {"concurrency": 4}}"#;
    let engine = engine(&[
        ("vibranium.config.json", config),
        ("services/users/users.api.json", API),
        ("services/users/crud.test.json", tests),
    ])?;
    let report = engine.fix(&CheckRequest::default())?;
    let paths: Vec<&str> = report.changes.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["services/users/crud.test.json"], "the config's defaults move is help only");
    assert!(report.not_applied.is_empty(), "{:?}", report.not_applied);
    Ok(())
}

#[test]
fn a_json_fix_the_run_cannot_apply_is_shown_as_suggested() -> Outcome<()> {
    let tests_path = "services/users/crud.test.json";
    let engine = engine(&[
        ("vibranium.config.json", CONFIG),
        ("services/users/users.api.json", API),
        (tests_path, EXPIRED_JSON),
    ])?;
    let certain_of = |report: &vc_engine::CheckReport| -> Vec<bool> {
        report.diagnostics.iter().flat_map(|found| &found.fixes).map(|fix| fix.certain).collect()
    };
    let checked = engine.check(&CheckRequest::default())?;
    assert_eq!(certain_of(&checked), [false], "a fix --fix cannot take is not printed as certain");
    let applied = engine.fix(&CheckRequest::default())?;
    assert!(applied.changes.is_empty(), "{:?}", applied.changes);
    assert_eq!(applied.not_applied.len(), 1, "{:?}", applied.not_applied);
    Ok(())
}

#[test]
fn json_defaults_retry_attempts_fix_applies() -> Outcome<()> {
    let config = "{\n  \"syntaxVersion\": 2,\n  \"profiles\": [{\"id\": \"dev\", \"default\": true}],\n  \"defaults\": {\"retry\": {\"attempts\": 1}}\n}\n";
    let engine = engine(&[("vibranium.config.json", config)])?;
    let report = engine.fix(&CheckRequest::default())?;
    let after: Vec<&str> = report.changes.files.iter().map(|file| file.after.as_str()).collect();
    assert_eq!(after.len(), 1, "{:?}", report.not_applied);
    assert!(after[0].contains("\"max\": 1") && !after[0].contains("attempts"), "{}", after[0]);
    Ok(())
}

#[test]
fn a_wrap_in_json_writes_a_json_list() -> Outcome<()> {
    let tests = r#"{"tags": "smoke", "tests": [{"id": "getsUser", "call": "users#get"}]}"#;
    let (paths, after) = fixed("json", tests)?;
    assert_eq!(paths, ["services/users/crud.test.json"]);
    assert_eq!(after[0], r#"{"tags": ["smoke"], "tests": [{"id": "getsUser", "call": "users#get"}]}"#);
    Ok(())
}

#[test]
fn the_json_defaults_help_is_json_and_says_max() -> Outcome<()> {
    let config = r#"{"syntaxVersion": 2, "profiles": [{"id": "dev", "default": true}], "defaults": {"retry": {"attempts": 1}, "concurrency": 4}}"#;
    let engine = engine(&[("vibranium.config.json", config), ("services/users/users.api.json", API)])?;
    let report = engine.check(&CheckRequest::default())?;
    let helps: Vec<String> = report.diagnostics.iter().flat_map(|found| found.help.clone()).collect();
    assert!(helps.iter().any(|help| help.contains(r#""limits": {"concurrency": 4}"#)), "{helps:?}");
    assert!(helps.iter().all(|help| !help.contains("limits: {")), "{helps:?}");
    assert!(helps.iter().any(|help| help.contains("max")), "{helps:?}");
    Ok(())
}
