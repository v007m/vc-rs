//! Background programs: output as it comes, a stop that ends the whole tree, a kill when the
//! handle drops, and a port that something listens on.

#![cfg(unix)]

use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rustix::process::{Pid, test_kill_process_group};
use vc_interfaces::{CommandError, CommandRunner, CommandSpec, RunningProcess};

use crate::ProcessRunner;

fn shell(line: &str, dir: &Path) -> CommandSpec {
    CommandSpec::new("sh", ["-c", line]).in_dir(dir)
}

/// Starts `line` in `dir` and waits for the `group` file it writes with `echo $$ > group`.
async fn started(line: &str, dir: &Path) -> (Arc<dyn RunningProcess>, Pid) {
    let process = ProcessRunner::new().spawn(&shell(line, dir)).await.unwrap();
    let group = dir.join("group");
    until("the program never wrote its group", || group.exists()).await;
    let leader = std::fs::read_to_string(&group).unwrap().trim().parse().ok().and_then(Pid::from_raw).unwrap();
    (process, leader)
}

/// Waits until `done`, which the OS makes true; fails with `what` after 30 s.
async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Whether nothing is left of the group `leader` leads.
fn gone(leader: Pid) -> bool {
    test_kill_process_group(leader).is_err()
}

#[tokio::test]
async fn output_shows_as_it_comes_and_a_stop_ends_the_whole_group() {
    let dir = tempfile::tempdir().unwrap();
    let line = "sleep 30 & echo $$ > group.part; mv group.part group; echo up; echo warm >&2; wait";
    let (process, leader) = started(line, dir.path()).await;
    until("no output", || process.so_far().stdout == b"up\n" && process.so_far().stderr == b"warm\n").await;
    assert!(process.running() && process.so_far().status.is_none());
    let output = process.stop(Duration::from_secs(5)).await.unwrap();
    assert!(!process.running() && output.stdout == b"up\n", "{output:?}");
    until("the background sleep outlived the stop", || gone(leader)).await;
}

#[tokio::test]
async fn a_program_that_ignores_sigterm_is_killed_after_the_grace() {
    let dir = tempfile::tempdir().unwrap();
    let line = "trap '' TERM; echo $$ > group.part; mv group.part group; while :; do sleep 1; done";
    let (process, leader) = started(line, dir.path()).await;
    let started = std::time::Instant::now();
    let output = process.stop(Duration::from_millis(200)).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(5) && output.status.is_none(), "{output:?}");
    until("the group outlived the kill", || gone(leader)).await;
}

#[tokio::test]
async fn dropping_the_handle_kills_the_group() {
    let dir = tempfile::tempdir().unwrap();
    let (process, leader) = started("sleep 30 & echo $$ > group.part; mv group.part group; wait", dir.path()).await;
    drop(process);
    until("the group outlived its handle", || gone(leader)).await;
}

#[tokio::test]
async fn an_exit_is_seen_with_its_status_and_last_words_and_a_later_stop_still_answers() {
    let dir = tempfile::tempdir().unwrap();
    let process = ProcessRunner::new().spawn(&shell("echo bye >&2; exit 3", dir.path())).await.unwrap();
    until("the exit was not seen", || !process.running()).await;
    let output = process.so_far();
    assert_eq!((output.status, output.stderr.as_slice()), (Some(3), b"bye\n".as_slice()));
    assert_eq!(process.stop(Duration::from_secs(5)).await.unwrap().status, Some(3));
}

#[tokio::test]
async fn output_keeps_the_tail_of_each_stream() {
    let dir = tempfile::tempdir().unwrap();
    let spec = shell("echo 0123456789; echo done", dir.path()).with_output_cap(8);
    let process = ProcessRunner::new().spawn(&spec).await.unwrap();
    until("the exit was not seen", || !process.running()).await;
    let output = process.so_far();
    assert!(output.truncated && output.stdout == b"89\ndone\n", "{:?}", String::from_utf8_lossy(&output.stdout));
}

#[tokio::test]
async fn listening_is_true_only_while_something_accepts_on_the_port() {
    let dir = tempfile::tempdir().unwrap();
    let process = ProcessRunner::new().spawn(&shell("sleep 30", dir.path())).await.unwrap();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    assert!(process.listening(port).await);
    drop(held);
    assert!(!process.listening(port).await);
    process.stop(Duration::ZERO).await.unwrap();
}

#[tokio::test]
async fn a_missing_program_or_a_folder_outside_the_root_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let missing = ProcessRunner::new().spawn(&CommandSpec::new("no-such-program-here", ["x"])).await.unwrap_err();
    assert_eq!(missing, CommandError::NotFound { program: "no-such-program-here".into() });
    std::fs::create_dir(dir.path().join("root")).unwrap();
    let outside = shell("true", dir.path()).confined(dir.path().join("root"));
    assert!(matches!(ProcessRunner::new().spawn(&outside).await, Err(CommandError::Escaped { .. })));
}
