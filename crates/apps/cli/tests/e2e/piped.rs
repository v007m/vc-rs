//! A `vc` process that a test drives over piped stdio: `vc mcp` and `vc sdk serve` share it, and
//! each keeps its own framing (newline JSON for MCP, `Content-Length` for the SDK).

use std::io::Write as _;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::cargo::cargo_bin;

use crate::Project;

/// A running `vc <args>` with stdin, stdout and stderr piped.
pub struct Piped {
    command: String,
    child: Child,
    input: ChildStdin,
}

impl Piped {
    /// Starts `vc <args>` in the project with its own home folder; the process and its stdout.
    pub fn start(project: &Project, args: &[&str]) -> (Self, ChildStdout) {
        let mut vc = std::process::Command::new(cargo_bin!("vc"));
        vc.current_dir(project.path()).args(args).env("HOME", project.home()).env("NO_COLOR", "1");
        let mut child = vc.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        (Self { command: format!("vc {}", args.join(" ")), child, input }, output)
    }

    /// Writes `bytes` to stdin and flushes them.
    pub fn send(&mut self, bytes: &[u8]) {
        self.input.write_all(bytes).unwrap();
        self.input.flush().unwrap();
    }

    /// The exit code, while stdin stays open; a process still running after `most` is a failure.
    pub fn exit_within(&mut self, most: Duration) -> Option<i32> {
        let started = Instant::now();
        while started.elapsed() < most {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.child.kill().ok();
        panic!("`{}` still ran {most:?} after its session ended", self.command);
    }

    /// Closes stdin and waits; the exit code and what was printed to stderr.
    pub fn stop(self) -> (Option<i32>, String) {
        drop(self.input);
        let output = self.child.wait_with_output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    }
}
