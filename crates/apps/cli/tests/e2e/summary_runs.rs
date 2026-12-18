//! A summarised test under the run's own rules (D1319, D1320, D1337, D1346, D1347):
//! `allowFailure` and `--strict`, `--bail` after a failed instance and after a failed summary,
//! Ctrl-C (a cancel reduces what ran as partial, an abort reduces nothing, neither hangs), the
//! partial head that says why, and the cluster count in the grid.

use std::process::Output;
use std::time::{Duration, Instant};

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::summary::{MOODS, moods, run, summary};
use crate::{CONFIG, Project, SCRIPTED, events, of_kind, said, scores};

/// [`MOODS`] gated so the angry cell fails: `passRate` 0.5 under 0.6.
fn failing() -> String {
    moods("      scores:\n        fits:\n          passRate: {$gte: 60%}\n")
}

/// [`failing`] with the test's own `allowFailure`.
fn allowed() -> String {
    failing()
        .replace("    call: assistant#ask\n", "    call: assistant#ask\n    allowFailure: {reason: model drifts}\n")
}

#[tokio::test(flavor = "multi_thread")]
async fn allow_failure_reports_a_failed_summary_as_allowed_and_the_run_passes() {
    let output = scores::run_over(scores::APIS, &allowed(), &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let shown = said(&output);
    assert!(shown.contains("⚠ summary allowed to fail: summary.scores.fits.passRate (mood=angry)"), "{shown}");
    assert!(!shown.contains("summary failed"), "{shown}");
    let json = run(&allowed(), &[]).await;
    let summary = summary(&json);
    assert_eq!((&summary["status"], &summary["failure"]["code"]), (&"allowedFailure".into(), &"V5150".into()));
    let finished = of_kind(&events(&json.stdout), "runFinished")[0].clone();
    assert_eq!(finished["totals"]["summariesFailed"], 0, "{finished:#}");
}

#[tokio::test(flavor = "multi_thread")]
async fn strict_fails_the_summary_allow_failure_would_have_allowed() {
    let output = run(&allowed(), &["--strict"]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!((&summary["status"], &summary["failure"]["code"]), (&"failed".into(), &"V5150".into()));
    let finished = of_kind(&events(&output.stdout), "runFinished")[0].clone();
    assert_eq!(finished["totals"]["summariesFailed"], 1, "{finished:#}");
}

#[tokio::test(flavor = "multi_thread")]
async fn bail_after_a_failed_instance_skips_the_rest_and_the_summary_is_partial() {
    let tests = moods("      scores:\n        fits:\n          passRate: {$gte: 10%}\n")
        .replace("value: '${example.want}'}", "value: '${example.want}', threshold: 1}");
    let output = run(&tests, &["--bail", "--concurrency", "1"]).await;
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!((&summary["status"], &summary["failure"]["code"]), (&"partial".into(), &"V5152".into()));
    assert_eq!((&summary["planned"], &summary["ran"]), (&16.into(), &7.into()), "row 2's first angry repeat fails");
    let why = "the summary is partial: 7 of 16 instances ran (9 blocked or skipped); its gates were not judged";
    assert_eq!(summary["failure"]["message"], why);
    let gates = summary["cells"].as_array().unwrap().iter().flat_map(|cell| cell["gates"].as_array().unwrap());
    assert!(gates.into_iter().all(|gate| gate["verdict"] == "notJudged"), "{summary:#}");
}

/// [`failing`] then, in the same file, a test of three slow calls the bail must not wait for.
fn then_slow() -> String {
    failing() + "  - id: waitsLong\n    call: scripted#slow\n    vars: {ms: 3000}\n    repeat: 3\n"
}

#[tokio::test(flavor = "multi_thread")]
async fn bail_after_a_failed_summary_cancels_the_tests_after_it() {
    let server = MockServer::start().await.unwrap();
    let tests = then_slow();
    let files = [
        CONFIG,
        SCRIPTED,
        ("services/assistant/assistant.api.yaml", scores::APIS),
        ("services/assistant/answers.test.yaml", &tests),
    ];
    let project = Project::new(&files);
    let started = Instant::now();
    let args = ["--reporter", "json", "--bail", "--concurrency", "1"];
    let output = project.run(&server.base_url(), &args).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    assert!(started.elapsed() < Duration::from_secs(8), "the bail waited for the slow test");
    assert_eq!(summary(&output)["status"], "failed");
    let slow = server.stats().await.unwrap().count("GET /slow");
    assert!(slow <= 1, "at most the call in flight when the summary failed: {slow}");
    let all = events(&output.stdout);
    let finished = of_kind(&all, "testFinished");
    let waited: Vec<&Value> =
        finished.into_iter().filter(|event| event["test"] == "assistant.answers#waitsLong").collect();
    assert!(waited.iter().all(|event| event["status"] != "passed"), "{waited:#?}");
}

/// `waitsInTurn`: a 20 s call, then a quick one, measured by their p95.
const WAITS: (&str, &str) = (
    "services/scripted/waits.test.yaml",
    "tests:\n  - id: waitsInTurn\n    call: scripted#slow\n    examples:\n      - {ms: 20000}\n      - {ms: 0}\n\
     \x20   vars: {ms: '${example.ms}'}\n    summary:\n      p95: {$lt: 30000ms}\n",
);

/// `held#hold` registers a cleanup that takes 20 s: cancelling does not stop it, only an abort.
const HELD: (&str, &str) = (
    "services/held/held.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: hold\n    method: POST\n    path: /echo\n    cleanup:\n      call: release\n",
        "  - id: release\n    path: /slow\n    query: {ms: '20000'}\n",
    ),
);

/// `holdsInTurn`: two instances, each held open by its cleanup.
const HOLDS: (&str, &str) = (
    "services/held/holds.test.yaml",
    "tests:\n  - id: holdsInTurn\n    call: held#hold\n    repeat: 2\n    summary:\n      p95: {$lt: 30000ms}\n",
);

/// Runs `test` one instance at a time, sends `interrupts` Ctrl-Cs 300 ms apart once a slow call
/// is in flight, and waits for `vc` to end.
#[cfg(unix)]
async fn interrupted(test: (&str, &str), interrupts: usize) -> (Output, Duration) {
    use std::process::{Command, Stdio};

    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, SCRIPTED, HELD, test]);
    let base = format!("vars.baseUrl={}", server.base_url());
    let mut vc = Command::new(env!("CARGO_BIN_EXE_vc"));
    vc.current_dir(project.path()).args(["run", "--set", &base, "--reporter", "json", "--concurrency", "1"]);
    vc.env("NO_COLOR", "1").env("HOME", project.home()).env("XDG_CONFIG_HOME", project.home());
    let child = vc.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let started = Instant::now();
    while server.stats().await.unwrap().count("GET /slow") == 0 {
        assert!(started.elapsed() < Duration::from_secs(20), "the slow call never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let pid = child.id().to_string();
    for _ in 0..interrupts {
        assert!(Command::new("kill").args(["-INT", &pid]).status().unwrap().success());
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let output = tokio::task::spawn_blocking(move || child.wait_with_output()).await.unwrap().unwrap();
    (output, started.elapsed())
}

/// One Ctrl-C cancels: the call in flight gets its grace period and is cut, the rest is skipped,
/// and the summary is reduced over what ran, partial and not judged.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ctrl_c_reduces_what_ran_as_a_partial_summary_without_waiting_for_the_rest() {
    let (output, took) = interrupted(WAITS, 1).await;
    assert!(took < Duration::from_secs(15), "Ctrl-C did not stop the slow call: {took:?}");
    assert_eq!(output.status.code(), Some(130), "{}", said(&output));
    let summary = summary(&output);
    assert_eq!((&summary["status"], &summary["failure"]["code"]), (&"partial".into(), &"V5152".into()));
    let why = "the summary is partial: 0 of 2 instances ran (2 blocked or skipped); its gates were not judged";
    assert_eq!(summary["failure"]["message"], why, "the cut call is not a sample");
    assert_eq!(summary["cells"][0]["gates"][0]["verdict"], "notJudged", "{summary:#}");
}

/// The third Ctrl-C aborts while an instance's cleanup still holds it open: nothing more is
/// reduced, and the run does not wait for the summary (D1337).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_abort_reduces_nothing_and_does_not_hang() {
    let (output, took) = interrupted(HOLDS, 3).await;
    assert!(took < Duration::from_secs(15), "the abort did not stop the run: {took:?}");
    assert_eq!(output.status.code(), Some(130), "{}", said(&output));
    let all = events(&output.stdout);
    assert!(of_kind(&all, "summaryFinished").is_empty(), "{}", said(&output));
    assert_eq!(of_kind(&all, "runFinished").len(), 1, "the run still ends: {}", said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_partial_head_says_it_was_picked_with_n_or_narrowed_by_var() {
    let gated = failing();
    let picked = scores::run_over(scores::APIS, &gated, &["assistant.answers#answersInMood:1"]).await;
    assert_eq!(picked.status.code(), Some(0), "a pick judges no gate: {}", said(&picked));
    let head =
        "summary  assistant.answers#answersInMood  partial: 1 of 16 instances ran (picked with :n); gates not judged";
    assert!(said(&picked).contains(head), "{}", said(&picked));
    let narrowed = scores::run_over(scores::APIS, &gated, &["--var", "mood=calm"]).await;
    assert_eq!(narrowed.status.code(), Some(0), "{}", said(&narrowed));
    let head = "partial: 8 of 16 instances ran (cells narrowed by --var); gates not judged";
    assert!(said(&narrowed).contains(head), "{}", said(&narrowed));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_grid_states_the_cluster_count_when_cluster_is_set() {
    let clustered = moods("      cluster: src\n      scores:\n        fits:\n          mean: {$gte: 0}\n");
    let output = scores::run_over(scores::APIS, &clustered, &[]).await;
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let shown = said(&output);
    assert!(shown.contains("4 rows · 2 clusters · 8 samples"), "{shown}");
    let plain =
        scores::run_over(scores::APIS, &MOODS.replace("<summary>", "      scores:\n        fits: {}\n"), &[]).await;
    assert!(!said(&plain).contains("cluster"), "{}", said(&plain));
}
