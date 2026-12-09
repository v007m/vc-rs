//! `vc sdk serve` serves the engine.v1 contract to an SDK over stdio (D334): a scripted SDK
//! initializes, compiles an overlay with an error and then one without, runs the program by its
//! handle against the mock, exports it as YAML and releases it. A client of another major
//! version, or a frame that is not one, ends the server with exit 2, never as a bug.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::cargo::cargo_bin;
use serde_json::{Value, json};
use vc_mock_server::MockServer;

use crate::{CONFIG, Project, USERS, said};

const EXTRA: &str = "services/users/extra.test.yaml";
const EXTRA_TEST: &str = "tests:\n  - id: listsAll\n    call: users#list\n";

/// An SDK over a running `vc sdk serve`.
struct Sdk {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Sdk {
    fn start(project: &Project) -> Self {
        let mut vc = std::process::Command::new(cargo_bin!("vc"));
        vc.current_dir(project.path()).args(["sdk", "serve"]).env("HOME", project.home()).env("NO_COLOR", "1");
        let mut child = vc.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, input, output }
    }

    fn send_raw(&mut self, bytes: &[u8]) {
        self.input.write_all(bytes).unwrap();
        self.input.flush().unwrap();
    }

    fn send(&mut self, message: &Value) {
        let body = message.to_string();
        self.send_raw(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes());
    }

    /// The next message on stdout.
    fn next(&mut self) -> Value {
        let mut length = None;
        loop {
            let mut line = String::new();
            assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "stdout ended");
            match line.trim_end().split_once(": ") {
                Some(("Content-Length", value)) => length = Some(value.parse::<usize>().unwrap()),
                None if line.trim_end().is_empty() => break,
                _ => {}
            }
        }
        let mut body = vec![0; length.unwrap()];
        self.output.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn ask(&mut self, id: u64, method: &str, params: &Value) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.next()
    }

    /// The exit code, while stdin stays open; a server still running after `most` is a failure.
    fn exit_within(&mut self, most: Duration) -> Option<i32> {
        let started = Instant::now();
        while started.elapsed() < most {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.child.kill().ok();
        panic!("`vc sdk serve` still ran {most:?} after its session ended");
    }

    /// Closes stdin and waits; the exit code and what was printed to stderr.
    fn stop(self) -> (Option<i32>, String) {
        drop(self.input);
        let output = self.child.wait_with_output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_sdk_compiles_runs_exports_and_releases_a_program() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[USERS]);
    project.write(CONFIG.0, &CONFIG.1.replace("http://x", &server.base_url()));
    let mut sdk = Sdk::start(&project);
    let hello = sdk.ask(1, "initialize", &json!({"contractVersion": "1.0.0"}));
    assert_eq!(hello["result"]["contractVersion"], "1.0.0", "{hello}");

    let broken =
        sdk.ask(2, "engine/compile", &json!({"overlay": {EXTRA: "tests:\n  - id: x\n    call: users#nope\n"}}));
    assert_eq!(broken["result"].get("program"), None, "{broken}");
    assert!(broken.to_string().contains("users#nope"), "the diagnostics name the bad reference: {broken}");
    let compiled = sdk.ask(3, "engine/compile", &json!({"overlay": {EXTRA: EXTRA_TEST}}));
    let program = compiled["result"]["program"].as_str().unwrap().to_owned();

    sdk.send(&json!({"jsonrpc": "2.0", "id": 4, "method": "engine/run", "params": {"program": program, "selection": {"ids": ["users.extra"]}}}));
    let mut events = Vec::new();
    let result = loop {
        let message = sdk.next();
        if message.get("id").is_some() {
            break message;
        }
        assert_eq!((&message["method"], &message["params"]["id"]), (&json!("engine/runEvent"), &json!(4)), "{message}");
        events.push(message["params"]["event"]["event"].clone());
    };
    assert_eq!(result["result"], Value::Null, "{result}");
    assert!(json!(events).to_string().contains("listsAll"), "{events:?}");

    let exported = sdk.ask(5, "engine/export", &json!({"program": program}));
    assert_eq!(exported["result"]["files"][EXTRA], EXTRA_TEST, "{exported}");
    let released = sdk.ask(6, "engine/release", &json!({"program": program}));
    assert_eq!(released["result"], json!({}), "{released}");
    let gone = sdk.ask(7, "engine/export", &json!({"program": program}));
    assert_eq!(gone["error"]["data"]["code"], "not_found", "{gone}");
    assert_eq!(sdk.stop(), (Some(0), String::new()));

    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count("GET /users"), 1, "the run sent the overlay's one request");
    assert!(!project.path().join(EXTRA).exists(), "nothing was written to the project");
}

#[test]
fn a_client_of_another_major_version_ends_the_server_with_exit_2() {
    let project = Project::new(&[CONFIG, USERS]);
    let mut sdk = Sdk::start(&project);
    let refused = sdk.ask(1, "initialize", &json!({"contractVersion": "2.1.0"}));
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("1.0.0") && message.contains("2.1.0"), "{refused}");
    let (code, stderr) = sdk.stop();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("another major version"), "{stderr}");
}

#[test]
fn a_client_that_stopped_reading_stdout_and_keeps_stdin_open_still_sees_the_server_exit_2() {
    let project = Project::new(&[CONFIG, USERS]);
    let mut sdk = Sdk::start(&project);
    for id in 0..5_000 {
        sdk.send(&json!({"jsonrpc": "2.0", "id": id, "method": "engine/check", "params": {}}));
    }
    sdk.send_raw(b"Content-Length: two\r\n\r\n");
    assert_eq!(sdk.exit_within(Duration::from_secs(25)), Some(2), "a write to the full stdout never returns");
}

#[test]
fn a_frame_that_is_not_one_ends_the_server_with_exit_2() {
    let project = Project::new(&[CONFIG, USERS]);
    let mut sdk = Sdk::start(&project);
    sdk.send_raw(b"Content-Length: 99999999999999999999\r\n\r\n");
    let broken = sdk.next();
    assert_eq!((&broken["error"]["code"], &broken["id"]), (&json!(-32_700), &Value::Null), "{broken}");
    let (code, stderr) = sdk.stop();
    assert_eq!(code, Some(2), "{stderr}");
    assert!(stderr.contains("Content-Length"), "{stderr}");
}

#[test]
fn an_sdk_that_closes_stdin_at_once_ends_the_server_quietly() {
    let project = Project::new(&[CONFIG, USERS]);
    let closed = project.vc(&["sdk", "serve"]).write_stdin("").output().unwrap();
    assert_eq!(closed.status.code(), Some(0), "{}", said(&closed));
    assert!(closed.stdout.is_empty() && closed.stderr.is_empty(), "{}", said(&closed));
}

#[test]
fn an_unknown_profile_is_refused_before_the_server_starts() {
    let project = Project::new(&[CONFIG, USERS]);
    let refused = project.vc(&["sdk", "serve", "--profile", "nope"]).write_stdin("").output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    assert!(said(&refused).contains("error: --profile: no profile `nope`"), "{}", said(&refused));
    assert!(refused.stdout.is_empty(), "stdout carries only the protocol: {}", said(&refused));
}

/// A server on a free local port that takes connections and never answers; its base URL.
fn silent_server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().collect();
        drop(held);
    }));
    url
}

#[test]
fn an_sdk_cancels_a_run_by_its_handle() {
    let project = Project::new(&[USERS]);
    project.write(CONFIG.0, &CONFIG.1.replace("http://x", &silent_server()));
    project.write(EXTRA, EXTRA_TEST);
    let mut sdk = Sdk::start(&project);
    assert!(sdk.ask(1, "initialize", &json!({"contractVersion": "1.0.0"})).get("result").is_some());
    let run = json!({"handle": "h1", "selection": {"ids": ["users.extra"]}});
    sdk.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "engine/run", "params": run}));
    let first = sdk.next();
    assert_eq!((&first["method"], &first["params"]["handle"]), (&json!("engine/runEvent"), &json!("h1")), "{first}");

    let cancel = json!({"run": "h1", "level": "CANCEL_LEVEL_ABANDON"});
    sdk.send(&json!({"jsonrpc": "2.0", "id": 3, "method": "engine/cancel", "params": cancel}));
    let mut answers = Vec::new();
    while answers.len() < 2 {
        let message = sdk.next();
        if message.get("id").is_some() {
            answers.push(message);
        }
    }
    answers.sort_by_key(|answer| answer["id"].as_i64());
    assert_eq!(answers[0]["result"], Value::Null, "the run ended: {}", answers[0]);
    assert_eq!(answers[1]["result"], json!({}), "the run was cancelled: {}", answers[1]);
    assert_eq!(sdk.stop(), (Some(0), String::new()));
}
