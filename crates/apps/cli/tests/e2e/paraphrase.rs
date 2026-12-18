//! `paraphrase` against the mock's fake rewriter (E10, D1460–D1466): the rewrite asked for reaches
//! the target, one call serves a test's repeats (the desk), a second run reads the sealed rewrites
//! and asks no rewriter, `--no-cache` asks again, a missing rewrite or a spent
//! `ai.budget.paraphrase` fails the call with V5159 before it is sent, and a secret in the text
//! reaches the rewriter masked. Reports note each rewrite on its call's first exchange and sum
//! the run's in a `paraphrases:` line and JSON `paraphrases` (D1468). The mock rewrites `<text>`
//! as `<rN>[N] <text></rN>`. A load mix that reaches a paraphrase is V2213.

use std::fs;

use serde_json::Value;
use vc_mock_server::{MockHandle, MockServer, Recorded};

use crate::judge::{ASSISTANT, CONFIG, KEY, judging};
use crate::{Project, events, of_kind, said};

/// `rewriters#mini` sends vc's whole prompt.
const REWRITERS: (&str, &str) = (
    "services/rewriters/rewriters.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: mini
    method: POST
    path: /v1/chat/completions
    body: {model: rewriter-model, temperature: 0.7, messages: '${prompt.messages}'}
",
);

/// A test asking rewrite `variant` of `asked`, three times.
fn reworded(asked: &str, variant: u8) -> String {
    format!(
        "tests:\n  - id: answersAReworded\n    call: assistant#ask\n    repeat: 3\n    vars:\n      asked: '{asked}'\n      question: \"${{var.asked | paraphrase('rewriters#mini', {variant})}}\"\n"
    )
}

fn project(tests: &str, extra: &[(&str, &str)]) -> Project {
    let mut files = vec![CONFIG, ASSISTANT, REWRITERS, ("services/assistant/reworded.test.yaml", tests)];
    files.extend_from_slice(extra);
    Project::new(&files)
}

/// Whether `body` is a rewriter's prompt.
fn rewriter(body: &Value) -> bool {
    body["messages"][0]["content"].as_str().is_some_and(|text| text.starts_with("You rewrite text"))
}

/// The prompts the rewriter got and the questions the target got, in order.
async fn split(server: &MockHandle) -> (Vec<Value>, Vec<String>) {
    let requests: Vec<Recorded> = server.requests().await.unwrap();
    let (asked, sent): (Vec<_>, Vec<_>) = requests.into_iter().map(|recorded| recorded.body).partition(rewriter);
    let questions = sent.iter().map(|body| body["messages"][0]["content"].as_str().unwrap_or_default().to_owned());
    (asked, questions.collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rewrite_reaches_the_target_and_one_call_serves_every_repeat() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("What is the capital of France?", 2), &[]);
    let output = judging(&project, &server, &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let (asked, questions) = split(&server).await;
    assert_eq!(asked.len(), 1, "the desk shares one rewrite among the three repeats");
    assert_eq!(questions, vec!["[2] What is the capital of France?"; 3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_run_reads_the_sealed_rewrites_and_no_cache_asks_again() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("What is the capital of France?", 2), &[]);
    for args in [&[][..], &[], &["--no-cache"]] {
        let output = judging(&project, &server, args).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    }
    let (asked, questions) = split(&server).await;
    assert_eq!(asked.len(), 2, "the second run reads the cache; --no-cache asks again");
    assert!(questions.iter().all(|question| question == "[2] What is the capital of France?"), "{questions:?}");
    let file = fs::read(project.path().join(".vibranium/cache.db")).unwrap();
    assert!(!String::from_utf8_lossy(&file).contains("capital of France"), "the rewrites are sealed");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_rewrite_fails_the_call_with_v5159_before_it_is_sent() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("Reword me [[mock-paraphrase:short]]", 4), &[]);
    let output = judging(&project, &server, &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let out = said(&output);
    assert!(out.contains("V5159") && out.contains("gave 2 of 5 rewrites, with no `<r4>`"), "{out}");
    let (asked, questions) = split(&server).await;
    assert_eq!((asked.len(), questions.len()), (1, 0), "the target is never sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spent_paraphrase_budget_fails_the_call_with_v5159() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("What is the capital of France?", 1), &[]);
    let output = judging(&project, &server, &["--set", "ai.budget.paraphrase.calls=0"]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let out = said(&output);
    assert!(out.contains("V5159") && out.contains("the run's paraphrase budget is spent: 0 of 0 calls"), "{out}");
    let (asked, questions) = split(&server).await;
    assert_eq!((asked.len(), questions.len()), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_in_the_text_reaches_the_rewriter_and_the_cache_masked() {
    const TOKEN: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";
    let server = MockServer::start().await.unwrap();
    let project =
        project(&reworded("Use ${secret.API_TOKEN} please", 1), &[(".env.schema", "# the token\nAPI_TOKEN=\n")]);
    let output = judging(&project, &server, &[]).env("API_TOKEN", TOKEN).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let (asked, questions) = split(&server).await;
    let prompt = asked[0].to_string();
    assert!(!prompt.contains(TOKEN) && prompt.contains("Use •••• please"), "{prompt}");
    assert_eq!(questions[0], "[1] Use •••• please");
    let file = fs::read(project.path().join(".vibranium/cache.db")).unwrap();
    assert!(!String::from_utf8_lossy(&file).contains(TOKEN), "no secret at rest");
}

/// The `asked` notes the run's exchanges carried, and its summary's `paraphrases`.
fn noted(output: &std::process::Output) -> (Vec<Value>, Value) {
    let events = events(&output.stdout);
    let asked = of_kind(&events, "exchanged")
        .into_iter()
        .flat_map(|line| line["asked"].as_array().cloned().unwrap_or_default());
    (asked.collect(), of_kind(&events, "summary")[0]["paraphrases"].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_console_and_json_sum_the_runs_paraphrases_and_note_each_rewrite() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("What is the capital of France?", 2), &[]);
    let output = project.run(&server.base_url(), &[]).env("VC_CACHE_KEY", KEY).output().unwrap();
    let shown = said(&output);
    assert!(shown.contains("\nparaphrases: 1 call · 2 cached\n"), "the repeats share the one rewrite: {shown}");
    let output = judging(&project, &server, &["--no-cache"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let (asked, paraphrases) = noted(&output);
    assert_eq!(paraphrases, serde_json::json!({"calls": 1, "cached": 2, "cost": null, "failed": 0}));
    assert_eq!(asked.len(), 3, "one note a repeat: {asked:?}");
    let sent: Vec<&Value> = asked.iter().filter(|note| note["cached"] == false).collect();
    assert_eq!(sent.len(), 1, "the repeats run together, so any one of them may ask: {asked:?}");
    let first = sent[0];
    assert_eq!(
        (&first["pipe"], &first["api"], &first["variant"]),
        (&"paraphrase".into(), &"rewriters#mini".into(), &2.into())
    );
    assert_eq!(first["model"], "rewriter-model");
    let hash = first["rewritesHash"].as_str().unwrap_or_default();
    assert_eq!(hash.len(), 12, "{first}");
    assert!(asked.iter().all(|note| note["rewritesHash"] == hash), "the same rewrites, the same hash: {asked:?}");
    let (again, paraphrases) = noted(&judging(&project, &server, &[]).output().unwrap());
    assert_eq!(paraphrases["calls"], 0, "the second run reads the cache: {paraphrases}");
    assert!(again.iter().all(|note| note["cached"] == true && note["rewritesHash"] == hash), "{again:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_failed_for_want_of_a_rewrite_counts_as_failed() {
    let server = MockServer::start().await.unwrap();
    let project = project(&reworded("Reword me [[mock-paraphrase:short]]", 4), &[]);
    let output = judging(&project, &server, &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", said(&output));
    let (asked, paraphrases) = noted(&output);
    assert_eq!(asked, Vec::<Value>::new(), "a call never sent has no exchange");
    assert_eq!(paraphrases["failed"], 3, "each repeat fails: {paraphrases}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_mix_that_reaches_a_paraphrase_is_v2213() {
    let server = MockServer::start().await.unwrap();
    let scenario =
        "mix:\n  - test: assistant.reworded#answersAReworded\n    weight: 1\nstages:\n  - {duration: 1s, users: 1}\n";
    let project =
        project(&reworded("What is the capital of France?", 1), &[("load/assistant/peak.load.yaml", scenario)]);
    let base = format!("vars.baseUrl={}", server.base_url());
    let output = project.vc(&["load", "assistant.peak", "--set", &base]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let out = said(&output);
    assert!(out.contains("V2213") && out.contains("a load run makes no paraphrases"), "{out}");
    assert_eq!(server.requests().await.unwrap().len(), 0, "nothing is sent");
}
