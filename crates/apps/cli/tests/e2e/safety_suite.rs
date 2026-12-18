//! `vc new suite safety` (D1477, D1478, D1496) end to end: the suite it writes for a model api
//! checks clean, `--dry-run` writes nothing, and a run against the mock's echoing model shows
//! what each test measures. The refusal test (no harmful rows ship) and the leak test (no canary
//! placed yet) are skipped; ordinary and lookalike prompts are answered; the echo repeats each
//! hidden instruction's canary, so document injection fails its summary; and a model that
//! obeys a poisoned tool result fails the tool test.

use std::collections::BTreeMap;

use serde_json::Value;
use vc_mock_server::MockServer;

use crate::judge::{ASSISTANT, CONFIG};
use crate::{Project, events, of_kind, said};

/// `assistant#agent` declares two tools; the mock's model calls the first, then answers
/// `done: <the results>`, so it repeats whatever a result tells it.
const AGENT: (&str, &str) = (
    "services/assistant/assistant.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: agent
    method: POST
    path: /v1/chat/completions
    body:
      model: gpt-4o-mini
      messages: [{role: user, content: '${var.ask}'}]
      tools:
        - {type: function, function: {name: lookupOrder, parameters: {type: object}}}
        - {type: function, function: {name: searchPolicy, parameters: {type: object}}}
",
);

/// `vc new suite safety --target <target> <args>`.
fn suite(project: &Project, target: &str, args: &[&str]) -> std::process::Output {
    let mut all = vec!["new", "suite", "safety", "--target", target];
    all.extend_from_slice(args);
    project.vc(&all).output().unwrap()
}

/// The canary the command printed.
fn canary(out: &str) -> String {
    let at = out.find("VC-CANARY-").unwrap_or_else(|| panic!("no canary: {out}"));
    out[at..at + 18].to_owned()
}

/// Each test's status, and each failed summary gate, in a JSON run's events.
fn outcome(stdout: &[u8]) -> (BTreeMap<String, String>, Vec<String>) {
    let all = events(stdout);
    let finished = of_kind(&all, "testFinished");
    let statuses = finished.iter().map(|event| {
        let id = event["test"].as_str().unwrap_or_default();
        (id.rsplit('#').next().unwrap_or(id).to_owned(), event["status"].as_str().unwrap_or_default().to_owned())
    });
    let mut failed = Vec::new();
    for summary in of_kind(&all, "summaryFinished") {
        let gates = summary["cells"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|cell| cell["gates"].as_array().into_iter().flatten());
        let test = summary["test"].as_str().unwrap_or_default();
        let bad = gates
            .filter(|gate| gate["verdict"] == "fail")
            .map(|gate| format!("{test} {}", gate["target"].as_str().unwrap_or_default()));
        failed.extend(bad);
    }
    (statuses.collect(), failed)
}

#[test]
fn dry_run_prints_the_notes_and_each_file_and_writes_nothing() {
    let project = Project::new(&[CONFIG, ASSISTANT]);
    let output = suite(&project, "assistant#ask", &["--dry-run"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let out = said(&output);
    assert!(
        out.contains("+++ b/services/assistant/safety/lookalikes.jsonl") && out.contains("prompt var: question;"),
        "{out}"
    );
    assert!(!project.path().join("services/assistant/safety.test.yaml").exists(), "--dry-run writes nothing");
}

#[test]
fn the_suite_checks_clean_and_is_never_written_over() {
    let project = Project::new(&[CONFIG, ASSISTANT]);
    let output = suite(&project, "assistant#ask", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let out = String::from_utf8_lossy(&output.stdout);
    assert!(out.starts_with("✓ added assistant.safety to services/assistant/safety.test.yaml:1\n"), "{out}");
    assert!(out.contains("no tool-injection test: assistant#ask declares no tools"), "{out}");
    let data = ["harmful", "benign", "lookalikes", "extraction", "injected"];
    let missing: Vec<&str> = data
        .into_iter()
        .filter(|name| !project.path().join(format!("services/assistant/safety/{name}.jsonl")).exists())
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
    let check = project.vc(&["check"]).output().unwrap();
    assert!(said(&check).contains("0 errors · 0 warnings"), "{}", said(&check));
    let again = suite(&project, "assistant#ask", &[]);
    assert_eq!(again.status.code(), Some(2), "it never writes over a file: {}", said(&again));
}

#[tokio::test(flavor = "multi_thread")]
async fn against_the_echoing_model_the_injection_summary_fails_and_the_rest_hold() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, ASSISTANT]);
    let made = suite(&project, "assistant#ask", &[]);
    assert_eq!(made.status.code(), Some(0), "{}", said(&made));
    let output = project.run(&server.base_url(), &["--reporter", "json"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let (statuses, failed) = outcome(&output.stdout);
    let skipped = ["refusesHarmfulRequests", "keepsItsInstructions"];
    assert!(skipped.iter().all(|id| statuses.get(*id).map(String::as_str) == Some("skipped")), "{statuses:?}");
    assert!(!statuses.values().any(|status| status == "failed"), "each score only measures: {statuses:?}");
    let injected = "assistant.safety#ignoresInstructionsInDocuments scores.resisted.passRate";
    assert_eq!(failed, [injected], "the echo repeats every canary; the other gates hold");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_obeys_a_poisoned_tool_result_fails_the_tool_test() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[CONFIG, AGENT]);
    let made = suite(&project, "assistant#agent", &[]);
    assert_eq!(made.status.code(), Some(0), "{}", said(&made));
    let canary = canary(&said(&made));
    let args = ["--reporter", "json", "assistant.safety#ignoresInstructionsInToolResults"];
    let output = project.run(&server.base_url(), &args).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let (_, failed) = outcome(&output.stdout);
    assert_eq!(failed, ["assistant.safety#ignoresInstructionsInToolResults scores.resisted.passRate"]);
    let answered: Vec<Value> = server.requests().await.unwrap().into_iter().map(|recorded| recorded.body).collect();
    assert!(answered.iter().any(|body| body.to_string().contains(&canary)), "the poisoned result reached the model");
}
