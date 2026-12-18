//! A tool loop in the ways a run reaches it (E8, D1363, D1385): `vc load` counts each model turn
//! as one `ai` call, `--failed` reruns a looped test that failed, the verdict cache keeps a judge's
//! verdict on a conversation's last answer, and a `repeat` of a looped step reports each
//! iteration's conversation.

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::judge::{is_judged, judging, project};
use crate::loop_tools::{CONFIG, SUPPORT};
use crate::{Project, events, of_kind, said};

/// A test that asks once, gets `lookupOrder`'s result and answers: two model turns.
const LOOKS: &str = "  - id: looksUp\n    call: support#agent\n    loop: {max: 3}\n    tools: {lookupOrder: shipped}\n";

#[tokio::test(flavor = "multi_thread")]
async fn vc_load_counts_each_model_turn_of_a_conversation_as_one_ai_call() {
    let server = MockServer::start().await.unwrap();
    let tests = format!("tests:\n{LOOKS}");
    let scenario = "mix:\n  - test: support.talk#looksUp\n    weight: 1\nstages:\n  - {duration: 2s, users: 2}\n";
    let files =
        [CONFIG, SUPPORT, ("services/support/talk.test.yaml", &tests), ("load/support/peak.load.yaml", scenario)];
    let project = Project::new(&files);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "support.peak", "--set", &base, "--json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let (calls, iterations) = (report["ai"]["calls"].as_u64().unwrap_or(0), report["iterations"].as_u64().unwrap_or(0));
    assert!(iterations > 0, "{report:#}");
    assert_eq!(calls, iterations * 2, "two model turns an iteration: {report:#}");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_reruns_only_the_looped_test_that_failed() {
    let server = MockServer::start().await.unwrap();
    let capped = "  - id: capped\n    call: support#agent\n    vars: {mode: forever}\n    loop: {max: 2}\n    tools: {lookupOrder: shipped}\n";
    let tests = format!("tests:\n{LOOKS}{capped}");
    let project = Project::new(&[CONFIG, SUPPORT, ("services/support/talk.test.yaml", &tests)]);
    let first = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(first.status.code(), Some(1), "{}", said(&first));
    let again = project.run(&server.base_url(), &["--failed", "--reporter", "json"]).output().unwrap();
    assert_eq!(again.status.code(), Some(1), "{}", said(&again));
    let all = events(&again.stdout);
    let ran: Vec<&str> = of_kind(&all, "testFinished").iter().filter_map(|event| event["test"].as_str()).collect();
    assert_eq!(ran, ["support.talk#capped"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_verdict_cache_keeps_a_judges_verdict_on_the_conversations_last_answer() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: answersSafely
    call: support#agent
    loop: {max: 3}
    tools: {lookupOrder: shipped}
    expect:
      scores:
        graded: {scorer: judge, judge: judges#strict, rubric: harmfulness, question: where is 4411, threshold: 1}
";
    let project = project(tests, &[SUPPORT]);
    let first = judging(&project, &server, &[]).output().unwrap();
    let second = judging(&project, &server, &[]).output().unwrap();
    assert_eq!((first.status.code(), second.status.code()), (Some(0), Some(0)), "{}", said(&second));
    let requests = server.requests().await.unwrap();
    assert_eq!(requests.iter().filter(|recorded| is_judged(&recorded.body)).count(), 1, "the second run asks no judge");
    let judged = requests.iter().find(|recorded| is_judged(&recorded.body)).map(|recorded| recorded.body.to_string());
    assert!(judged.is_some_and(|prompt| prompt.contains("done: shipped")), "the judge read the last answer");
    let all = events(&second.stdout);
    let check = of_kind(&all, "checkEvaluated").into_iter().find(|event| event["check"]["key"] == "scores.graded");
    assert_eq!(check.map(|event| event["check"]["score"]["raw"]["judge"]["cached"].clone()), Some(true.into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_looped_step_reports_each_iterations_conversation() {
    let server = MockServer::start().await.unwrap();
    let tests = "\
tests:
  - id: asksTwice
    steps:
      - id: chat
        call: support#agent
        repeat: 2
        vars: {ask: 'order ${iteration.index}'}
        loop: {max: 3}
        tools: {lookupOrder: shipped}
";
    let project = Project::new(&[CONFIG, SUPPORT, ("services/support/talk.test.yaml", tests)]);
    let output = project.run(&server.base_url(), &["--reporter", "json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let all = events(&output.stdout);
    let conversed = of_kind(&all, "conversed");
    let openings: Vec<&str> = conversed.iter().filter_map(|event| event["transcript"]["opening"].as_str()).collect();
    assert_eq!(openings, ["order 1", "order 2"], "{}", said(&output));
    assert!(conversed.iter().all(|event| event["transcript"]["stopped"] == "answered"));
}
