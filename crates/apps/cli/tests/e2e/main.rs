//! End-to-end runs of the real `vc` binary against an in-process mock server: auth, lifecycle
//! blocks and cleanups, retries and backoff, polls, loops, the per-host limit, timing checks, load
//! thresholds, the config layers, `--changed`, `command:` actions, hooks, computed bodies, file,
//! form and multipart bodies, `graphql`, `sse`, `websocket` and `grpc` apis, client certificates and
//! `vc check` of their files, `awsSigV4` signatures and `jwt` tokens the mock checks, the report files, `vc call`,
//! `vc explain`, the completion scripts, `vc guide --list` and every lesson's answers, `vc ui`,
//! `vc sync` with `source.headers`, `vc sdk serve`, an executor plugin's api type, and the docs
//! playground printing what `vc run` prints.
//! Each test gets its own project, home folder and server.

#![cfg(test)]

mod ai;
mod alerts;
mod allowed;
mod approvals;
mod attempts;
mod auth;
mod bodies;
mod cache;
mod call;
mod capture;
mod changed;
mod command;
mod command_windows;
mod completion;
mod demo;
mod device;
mod digest;
mod examples;
mod exchange;
mod explain;
mod generated;
mod graphql;
mod graphql_errors;
mod graphql_saves;
mod grpc;
mod grpc_import;
mod grpc_reflection;
mod guide;
mod guide_answers;
mod history;
mod hooks;
mod import;
mod import_dataset;
mod json_files;
mod jsonrpc;
mod judge;
mod judge_budget;
mod judge_cache;
mod judge_modes;
mod judge_presets;
mod judge_reports;
mod jwt;
mod labels;
mod layers;
mod lifecycle;
mod load;
mod load_ai;
mod load_scores;
mod load_warnings;
mod loop_cases;
mod loop_formats;
mod loop_masking;
mod loop_runs;
mod loop_scores;
mod loop_tools;
mod loop_user;
mod matrix;
mod mcp;
mod migrate;
mod mock;
mod mtls;
mod mtls_check;
mod paraphrase;
mod paths;
mod piped;
mod playground;
mod plugin;
mod plugin_executor;
mod plugin_format;
mod plugin_format_runs;
mod plugin_scorer;
mod plugin_scorer_runs;
mod plugin_scorer_security;
mod plugin_types;
mod redaction;
mod report_dir;
mod reports;
mod safety_suite;
mod scheduling;
mod scores;
mod scores_reports;
mod scores_safety;
mod scores_text;
mod scores_tools;
mod sdk;
mod secrets;
mod setup;
mod sigv4;
mod spec_headers;
mod sse;
mod summary;
mod summary_compare;
mod summary_groups;
mod summary_metrics;
mod summary_reports;
mod summary_runs;
mod tags;
mod teardown;
mod timing;
mod transforms;
mod tui;
mod ui;
mod values;
mod websocket;

#[path = "../common/port.rs"]
mod port;
#[path = "../common/project.rs"]
mod project;

use std::path::Path;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
pub(crate) use project::Project;
use serde_json::Value;

/// The default profile, and every body kept, so a passing stream call's messages reach the reports.
pub(crate) const STREAM_CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\nhistory: {bodies: all}\n",
);

/// The config every project starts from: a default profile and the base URL `--set` replaces.
pub(crate) const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x', word: x}\n",
);

/// `users#list`, and `users#create`, whose cleanup is `users#remove`.
pub(crate) const USERS: (&str, &str) = (
    "services/users/users.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: list\n    path: /users\n",
        "  - id: create\n    method: POST\n    path: /users\n    body: {name: someone}\n",
        "    expect: {status: 201}\n    cleanup:\n      call: remove\n      vars: {userId: '${response.body.id}'}\n",
        "  - id: remove\n    method: DELETE\n    path: /users/${var.userId}\n    vars: {userId: 0}\n",
        "    expect: {status: 204}\n",
    ),
);

/// The same three apis over `/orders`.
pub(crate) const ORDERS: (&str, &str) = (
    "services/orders/orders.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: list\n    path: /orders\n",
        "  - id: create\n    method: POST\n    path: /orders\n    body: {item: book}\n",
        "    expect: {status: 201}\n    cleanup:\n      call: remove\n      vars: {orderId: '${response.body.id}'}\n",
        "  - id: remove\n    method: DELETE\n    path: /orders/${var.orderId}\n    vars: {orderId: 0}\n",
        "    expect: {status: 204}\n",
    ),
);

/// `scripted#slow` (`/slow?ms=`), `scripted#flaky`, `scripted#poll` and `scripted#echo`.
pub(crate) const SCRIPTED: (&str, &str) = (
    "services/scripted/scripted.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: slow\n    path: /slow\n    vars: {ms: 0}\n    query: {ms: '${var.ms}'}\n",
        "  - id: flaky\n    path: /flaky\n    vars: {key: k}\n    query: {key: '${var.key}', failTimes: '1'}\n",
        "  - id: poll\n    path: /poll/job\n    query: {after: '3'}\n",
        "  - id: echo\n    method: POST\n    path: /echo\n",
    ),
);

impl Project {
    /// `vc <args>` in the project, with no colour, its own home and no `VC_*` or `VIB_*` from outside.
    pub(crate) fn vc(&self, args: &[&str]) -> Command {
        let mut vc = cargo_bin_cmd!("vc");
        vc.current_dir(self.path()).args(args).env("NO_COLOR", "1");
        isolate(&mut vc, self.home());
        vc
    }

    /// `vc run --set vars.baseUrl=<base> <args>`.
    pub(crate) fn run(&self, base: &str, args: &[&str]) -> Command {
        let base = format!("vars.baseUrl={base}");
        let mut vc = self.vc(&["run", "--set", &base]);
        vc.args(args);
        vc
    }
}

fn isolate(vc: &mut Command, home: &Path) {
    vc.env("HOME", home).env("XDG_CONFIG_HOME", home).env_remove("APPDATA").env_remove("XDG_DATA_HOME");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("VIB_") || name.to_string_lossy().starts_with("VC_") {
            vc.env_remove(name);
        }
    }
}

/// A copy of this build's `name` binary alone in a new folder, so it finds nothing beside it.
pub(crate) fn alone(name: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let built = std::path::Path::new(env!("CARGO_BIN_EXE_vc")).with_file_name(&file);
    let copy = folder.path().join(file);
    std::fs::copy(built, &copy).unwrap();
    (folder, copy)
}

/// The JSON lines a `--reporter json` run printed.
pub(crate) fn events(stdout: &[u8]) -> Vec<Value> {
    let text = String::from_utf8_lossy(stdout);
    text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

/// The `event` lines of `kind`.
pub(crate) fn of_kind<'e>(events: &'e [Value], kind: &str) -> Vec<&'e Value> {
    events.iter().filter(|event| event["event"] == kind).collect()
}

/// Ends a served `child` with Ctrl-C and expects exit 0; the rest of its `stdout`, then the
/// stderr `logs` gathered.
#[cfg(unix)]
pub(crate) fn interrupted(
    child: &mut std::process::Child,
    stdout: &mut impl std::io::Read,
    logs: std::thread::JoinHandle<String>,
) -> (String, String) {
    use rustix::process::{Pid, Signal, kill_process};
    let pid = Pid::from_raw(i32::try_from(child.id()).unwrap()).unwrap();
    kill_process(pid, Signal::INT).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    (rest, logs.join().unwrap())
}

/// Stdout and stderr together, for messages that may go to either.
pub(crate) fn said(output: &std::process::Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// `days` days from now, for certificate validity windows.
pub(crate) fn days(days: i64) -> std::time::SystemTime {
    let span = std::time::Duration::from_hours(24 * days.unsigned_abs());
    let now = std::time::SystemTime::now();
    if days < 0 { now - span } else { now + span }
}
