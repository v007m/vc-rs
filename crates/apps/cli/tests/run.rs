//! `vc run`, `vc plan` and `vc list` against the in-process mock server.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::PredicateBooleanExt;
use predicates::str;
use tempfile::TempDir;
use vc_mock_server::MockServer;

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
);
const USERS: (&str, &str) = (
    "services/users/users.api.yaml",
    "baseUrl: ${var.baseUrl}\napis:\n  - id: list\n    name: List users\n    path: /users\n  - id: missing\n    path: /users/999\n",
);
const PASSING: (&str, &str) = (
    "services/users/crud.test.yaml",
    "tests:\n  - id: listsUsers\n    name: Lists users\n    call: users#list\n    expect: {status: 200}\n",
);
const FAILING: (&str, &str) = (
    "services/users/broken.test.yaml",
    "tests:\n  - id: readsMissingUser\n    call: users#missing\n    expect: {status: 200}\n",
);
/// A failing test whose vars are generated, so its seed is worth repeating.
const FAKED: (&str, &str) = (
    "services/users/broken.test.yaml",
    "tests:\n  - id: readsMissingUser\n    call: users#missing\n    vars: {email: '${fake.internet.email}'}\n    expect: {status: 200}\n",
);

fn project(files: &[(&str, &str)]) -> std::io::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    for (path, text) in files {
        let file = dir.path().join(path);
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, text)?;
    }
    Ok(dir)
}

fn vc(dir: &Path, args: &[&str]) -> Command {
    let mut vc = cargo_bin_cmd!("vc");
    vc.current_dir(dir).args(args).env("NO_COLOR", "1");
    vc
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passing_run_exits_0_and_writes_ctrf_and_junit() {
    let server = MockServer::start().await.unwrap();
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    vc(dir.path(), &["run", "--set", &base, "--report", "ctrf,junit", "--out", "out"])
        .assert()
        .code(0)
        .stdout(str::contains("users.crud#listsUsers"));
    let ctrf: serde_json::Value = serde_json::from_slice(&fs::read(dir.path().join("out/ctrf.json")).unwrap()).unwrap();
    assert_eq!(ctrf["results"]["summary"]["passed"], 1, "{ctrf:#}");
    let junit = fs::read_to_string(dir.path().join("out/junit.xml")).unwrap();
    assert!(junit.contains("listsUsers"), "{junit}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_run_that_generates_data_exits_1_and_prints_its_seed() {
    let server = MockServer::start().await.unwrap();
    let dir = project(&[CONFIG, USERS, PASSING, FAKED]).unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    vc(dir.path(), &["run", "--set", &base, "--seed", "42", "--out", "out"])
        .assert()
        .code(1)
        .stderr(str::contains("seed 42: pass `--seed 42`"));
    assert!(dir.path().join("out/ctrf.json").is_file(), "ctrf is the default report");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_run_with_no_generated_data_prints_no_seed_hint() {
    let server = MockServer::start().await.unwrap();
    let dir = project(&[CONFIG, USERS, PASSING, FAILING]).unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    let args = ["run", "--set", &base, "--seed", "42", "--report", "ctrf,junit", "--out", "out"];
    let run = vc(dir.path(), &args).assert().code(1);
    run.stderr(str::contains("--seed").not());
    let ctrf: serde_json::Value = serde_json::from_slice(&fs::read(dir.path().join("out/ctrf.json")).unwrap()).unwrap();
    assert_eq!(ctrf["results"]["extra"]["seed"], 42, "the report keeps the seed (D131): {ctrf:#}");
    let junit = fs::read_to_string(dir.path().join("out/junit.xml")).unwrap();
    assert!(junit.contains("<property name=\"seed\" value=\"42\"/>"), "{junit}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_json_reporter_prints_json_lines() {
    let server = MockServer::start().await.unwrap();
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = vc(dir.path(), &["run", "--set", &base, "--reporter", "json"]).assert().code(0).get_output().clone();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let first = stdout.lines().next().unwrap();
    assert!(serde_json::from_str::<serde_json::Value>(first).is_ok(), "{stdout}");
}

/// The NDJSON a run printed, with every number zeroed, since timings differ between runs.
fn ndjson(output: &std::process::Output) -> serde_json::Result<Vec<serde_json::Value>> {
    fn zeroed(value: serde_json::Value) -> serde_json::Value {
        match value {
            serde_json::Value::Number(_) => 0.into(),
            serde_json::Value::Array(items) => items.into_iter().map(zeroed).collect(),
            serde_json::Value::Object(map) => map.into_iter().map(|(key, value)| (key, zeroed(value))).collect(),
            other => other,
        }
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.lines().map(|line| serde_json::from_str(line).map(zeroed)).collect()
}

/// D264: `--json` is `--reporter json`, and cannot be given beside `--reporter`.
#[tokio::test(flavor = "multi_thread")]
async fn json_is_the_json_reporter_under_a_shorter_name() {
    let server = MockServer::start().await.unwrap();
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    let base = format!("vars.baseUrl={}", server.base_url());
    let printed = |flags: &[&str]| {
        let args = [&["run", "--set", base.as_str(), "--out", "out"][..], flags].concat();
        ndjson(vc(dir.path(), &args).assert().code(0).get_output()).unwrap()
    };
    let (alias, reporter) = (printed(&["--json"]), printed(&["--reporter", "json"]));
    assert!(alias.len() > 2, "{alias:?}");
    assert_eq!(alias, reporter);
    vc(dir.path(), &["run", "--json", "--reporter", "spec"]).assert().code(2).stderr(str::contains("--reporter"));
}

#[test]
fn a_selector_that_matches_nothing_exits_2() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    vc(dir.path(), &["run", "orders.flow"]).assert().code(2);
}

#[test]
fn an_unsupported_reporter_exits_2_with_help() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    vc(dir.path(), &["run", "--reporter", "dots"]).assert().code(2).stderr(str::contains("not supported yet"));
}

#[test]
fn plan_json_lists_the_instances() {
    let dir = project(&[CONFIG, USERS, PASSING, FAILING]).unwrap();
    let output = vc(dir.path(), &["plan", "--json", "--repeat", "2"]).assert().code(0).get_output().clone();
    let plan: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let instances: usize =
        plan["files"].as_array().unwrap().iter().map(|file| file["instances"].as_array().unwrap().len()).sum();
    assert_eq!(instances, 4, "{plan:#}");
}

#[test]
fn plan_prints_the_tree() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    vc(dir.path(), &["plan"]).assert().code(0).stdout(str::starts_with("plan  ")).stdout(str::contains("listsUsers"));
}

#[test]
fn list_prints_tests_apis_and_files() {
    let dir = project(&[CONFIG, USERS, PASSING, FAILING]).unwrap();
    vc(dir.path(), &["list", "tests"])
        .assert()
        .code(0)
        .stdout("users.broken#readsMissingUser\nusers.crud#listsUsers  Lists users\n");
    let output = vc(dir.path(), &["list", "apis", "--json"]).assert().code(0).get_output().clone();
    let apis: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let ids: Vec<&str> = apis.as_array().unwrap().iter().map(|api| api["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["users#list", "users#missing"]);
    let output = vc(dir.path(), &["list", "files", "--json"]).assert().code(0).get_output().clone();
    let files: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(files.as_array().unwrap().len(), 3, "{files:#}");
}

#[test]
fn list_tests_takes_a_path_selector() {
    let dir = project(&[CONFIG, USERS, PASSING, FAILING]).unwrap();
    vc(dir.path(), &["list", "tests", "services/users/crud.test.yaml"])
        .assert()
        .code(0)
        .stdout("users.crud#listsUsers  Lists users\n");
}

#[test]
fn a_relative_path_with_no_base_url_names_the_api_and_how_to_set_one() {
    let api = ("services/users/users.api.yaml", "apis:\n  - id: list\n    path: /users\n");
    let dir = project(&[CONFIG, api, PASSING]).unwrap();
    let message = "error[V5111]: `users#list` sends to `/users`, which is not a full URL: no `baseUrl` is set for \
                   `users` (profile dev); help: add `baseUrl: ${var.usersUrl}` to its api file and set `usersUrl` in \
                   the config, a profile, or with `--set vars.usersUrl=http://…`";
    vc(dir.path(), &["run"]).assert().code(1).stdout(str::contains(message));
}

#[test]
fn run_tag_nope_exits_2_with_the_reason_and_no_report() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    vc(dir.path(), &["run", "--tag", "nope", "--out", "out"])
        .assert()
        .code(2)
        .stderr(str::contains("error: no test has the tag `nope`"))
        .stderr(str::contains("help: `vc list tests` lists the tests and their tags"));
    assert!(!dir.path().join("out").exists(), "no report was written");
    assert!(!dir.path().join(".vibranium/history.db").exists(), "no history row was stored");
    vc(dir.path(), &["plan", "--tag", "nope"]).assert().code(2).stderr(str::contains("no test has the tag `nope`"));
    vc(dir.path(), &["run", "--grep", "zzz"]).assert().code(2).stderr(str::contains("no test matches `--grep zzz`"));
}

#[test]
fn list_tests_tag_nope_exits_0_with_a_note() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    vc(dir.path(), &["list", "tests", "-t", "nope"])
        .assert()
        .code(0)
        .stdout("")
        .stderr(str::contains("no test has the tag `nope`"));
}

#[test]
fn a_project_with_no_tests_is_refused_by_run_and_noted_by_list() {
    let dir = project(&[CONFIG, USERS]).unwrap();
    vc(dir.path(), &["run"]).assert().code(2).stderr(str::contains("the project has no tests"));
    vc(dir.path(), &["list", "tests"]).assert().code(0).stderr(str::contains("the project has no tests"));
}

#[test]
fn a_refused_json_run_prints_one_json_event() {
    let calls_nothing: (&str, &str) =
        ("services/users/bad.test.yaml", "tests:\n  - id: getsUser\n    call: sample#nope\n");
    let dir = project(&[CONFIG, USERS, calls_nothing]).unwrap();
    for flag in [&["--json"][..], &["--reporter", "json"]] {
        let mut args = vec!["run"];
        args.extend_from_slice(flag);
        let output = vc(dir.path(), &args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        let out = String::from_utf8_lossy(&output.stdout);
        let event: serde_json::Value =
            serde_json::from_str(out.trim()).unwrap_or_else(|error| panic!("{error}: {out}"));
        assert_eq!(event["event"], "runRefused", "{out}");
        assert_eq!(event["check"]["summary"]["errors"], 1, "{out}");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("error[V2003]") && said.contains("nothing ran"), "{said}");
    }
}

/// `files` committed in a new git repository, long ago, with the run's output ignored.
fn committed(files: &[(&str, &str)]) -> std::io::Result<TempDir> {
    let dir = project(files)?;
    fs::write(dir.path().join(".gitignore"), ".vibranium/\nout/\n")?;
    for args in
        [&["init", "-q"][..], &["add", "-A"], &["-c", "user.email=a@b", "-c", "user.name=a", "commit", "-qm", "i"]]
    {
        let old = "2020-01-01T00:00:00";
        let mut git = std::process::Command::new("git");
        git.args(args).current_dir(dir.path()).env("GIT_AUTHOR_DATE", old).env("GIT_COMMITTER_DATE", old);
        let git = git.status()?;
        assert!(git.success(), "git {args:?}");
    }
    Ok(dir)
}

#[test]
fn changed_with_nothing_touched_is_a_note_and_exit_0() {
    let dir = committed(&[CONFIG, USERS, PASSING]).unwrap();
    let note = "note: no test is touched by the changes since `HEAD`";
    vc(dir.path(), &["run", "--changed", "--out", "out"]).assert().code(0).stdout("").stderr(str::contains(note));
    assert!(!dir.path().join("out").exists(), "no report was written");
    assert!(!dir.path().join(".vibranium/history.db").exists(), "no history row was stored");
    vc(dir.path(), &["plan", "--changed"]).assert().code(0).stdout("").stderr(str::contains(note));
    vc(dir.path(), &["run", "--changed-since", "7d"])
        .assert()
        .code(0)
        .stderr(str::contains("note: no test is touched by the changes since `7d`"));
}

#[test]
fn an_empty_selection_under_the_json_reporter_is_one_nothing_selected_line() {
    let dir = project(&[CONFIG, USERS, PASSING]).unwrap();
    let out = vc(dir.path(), &["run", "--tag", "nope", "--reporter", "json"]).assert().code(2).get_output().clone();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let event: serde_json::Value = serde_json::from_str(stdout.trim_end()).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert_eq!(event, serde_json::json!({"event": "nothingSelected", "reason": "no test has the tag `nope`"}));
}
