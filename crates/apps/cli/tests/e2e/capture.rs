//! Capture mode (#187): with `VC_CAPTURE` set, two runs of the same project print and store the
//! same, durations and times included, though the server answers at its own pace; the files go
//! in plan order and the run draws from seed 42.

use vc_mock_server::{MockHandle, MockServer};

use crate::{CONFIG, Project, SCRIPTED, USERS};

/// Two files: the first waits on `/slow`, so without plan order the second would finish first.
const FILES: [(&str, &str); 2] = [
    ("services/scripted/waits.test.yaml", "tests:\n  - id: waitsLong\n    call: scripted#slow\n    vars: {ms: 120}\n"),
    (
        "services/users/crud.test.yaml",
        "tests:\n  - id: listsUsers\n    call: users#list\n  - id: listsAgain\n    call: users#list\n",
    ),
];

/// What a captured `vc run` of a fresh project printed (but the `reports` line, which names the
/// project's own folder), and what `vc history` then shows. The stand-in timings are keyed by
/// URL, port included, so takes that should match share a server.
fn captured(server: &MockHandle, start: &str) -> (String, String) {
    let project = Project::new(&[CONFIG, SCRIPTED, USERS, FILES[0], FILES[1]]);
    let ran = project.run(&server.base_url(), &[]).env("VC_CAPTURE", start).output().unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    let listed = project.vc(&["history"]).env("TZ", "UTC").output().unwrap();
    let printed = String::from_utf8_lossy(&ran.stdout);
    let printed: String =
        printed.lines().filter(|line| !line.starts_with("reports ")).flat_map(|line| [line, "\n"]).collect();
    (printed, String::from_utf8_lossy(&listed.stdout).into_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn two_captured_runs_print_and_store_the_same() {
    let server = MockServer::start().await.unwrap();
    let (first, second) = (captured(&server, "1"), captured(&server, "1"));
    assert_eq!(first, second);
    let (printed, listed) = first;
    let waits = printed.find("waitsLong").unwrap();
    assert!(waits < printed.find("listsUsers").unwrap(), "plan order:\n{printed}");
    assert!(listed.contains("2026-11-02"), "the clock starts on the docs' morning:\n{listed}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_captured_run_starts_at_the_time_vc_capture_names() {
    let server = MockServer::start().await.unwrap();
    let (_, listed) = captured(&server, "1793614620000");
    assert!(listed.contains("10:17"), "2026-11-02 10:17 UTC:\n{listed}");
}
