//! `judge` scores against the mock's fake judge (E6, D1232–D1255): a pass, a fail (V5145), an
//! `unknown` that never fails its call (V5147, D1247), the detail the driver adds, samples, the
//! isolated scope a judge api renders in (D1234), a secret masked before the judge sees it
//! (D1244), and the contexts a judge reads by default (D1269). The subject echoes its question,
//! so a `[[mock-verdict:<word>]]` in it picks the verdict of the judge that grades it.

use std::process::Output;

use assert_cmd::Command;

use serde_json::{Value, json};
use vc_mock_server::{MockHandle, MockServer, Recorded};

use crate::{Project, events, of_kind, said};

/// The default profile, the base URL `--set` replaces, and `note`, which a judge api reads.
pub const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x', note: from-config}\n",
);

/// `assistant#ask` echoes its question; `assistant#rag` answers through `/echo` with two
/// sources as its contexts.
pub const ASSISTANT: (&str, &str) = (
    "services/assistant/assistant.api.yaml",
    "\
baseUrl: ${var.baseUrl}
ai: {format: openai-chat}
apis:
  - id: ask
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4o-mini, messages: [{role: user, content: '${var.question}'}]}
  - id: rag
    method: POST
    path: /echo
    ai: {format: custom, paths: {text: body.answer, contexts: body.sources}}
    body: {answer: Refunds take 5 days., sources: [Refunds reach the card in 5 days., Shipping is free.]}
",
);

/// The judges file: `judges#strict` and `judges#weighted` (logprobs, spread by the mock) grade,
/// `judges#small` embeds; `strict` sends the config's `note`, which no test's var may replace.
/// An api no score names reads `prompt` unbound (V2221), so a project holds only those it names.
const JUDGES: &str = "baseUrl: ${var.baseUrl}\nai: {format: openai-chat}\napis:\n";

/// Each judge api by its ID, as a block of [`JUDGES`].
const JUDGE_APIS: [(&str, &str); 3] = [
    (
        "strict",
        "  - id: strict\n    method: POST\n    path: /v1/chat/completions\n    body: {model: judge-model, temperature: 0, user: '${var.note}', messages: '${prompt.messages}'}\n",
    ),
    (
        "weighted",
        "  - id: weighted\n    method: POST\n    path: /v1/chat/completions\n    query: {logprobs: spread}\n    body: {model: judge-model, logprobs: true, top_logprobs: 5, messages: '${prompt.messages}'}\n",
    ),
    (
        "small",
        "  - id: small\n    method: POST\n    path: /v1/embeddings\n    ai: {format: openai-embeddings}\n    body: {model: embed-model, input: '${prompt.texts}'}\n",
    ),
];

/// The judges file holding each judge api `tests` names.
pub fn judges(tests: &str) -> String {
    let named = JUDGE_APIS.iter().filter(|(id, _)| tests.contains(&format!("judges#{id}")));
    named.fold(JUDGES.to_owned(), |file, (_, api)| file + api)
}

/// Where [`judges`] goes.
const JUDGES_FILE: &str = "services/judges/judges.api.yaml";

/// A run's output and what the mock's LLM routes received.
pub struct Ran {
    pub output: Output,
    pub requests: Vec<Recorded>,
}

impl Ran {
    /// Stdout and stderr together.
    pub fn said(&self) -> String {
        said(&self.output)
    }

    /// The bodies of the judge prompts sent.
    pub fn judged(&self) -> Vec<&Value> {
        self.requests.iter().map(|recorded| &recorded.body).filter(|body| is_judged(body)).collect()
    }

    /// The JSON report's check of the score `label`.
    pub fn check(&self, label: &str) -> Value {
        let events = events(&self.output.stdout);
        let key = format!("scores.{label}");
        let checks = of_kind(&events, "checkEvaluated");
        let found = checks.into_iter().map(|event| &event["check"]).find(|check| check["key"] == key.as_str());
        found.cloned().unwrap_or_else(|| panic!("no check {key}: {}", self.said()))
    }
}

/// The cache key each run here is given, so no model score reaches for the OS keychain.
pub const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// A project of `tests` (the file `services/assistant/answers.test.yaml`) with the judges it
/// names, then `extra`, which may write over the config.
pub fn project(tests: &str, extra: &[(&str, &str)]) -> Project {
    let judges = judges(tests);
    let mut files = vec![CONFIG, ASSISTANT, (JUDGES_FILE, &judges), ("services/assistant/answers.test.yaml", tests)];
    files.extend_from_slice(extra);
    Project::new(&files)
}

/// `vc run --reporter json <args>` in `project` against `server`, under [`KEY`].
pub fn judging(project: &Project, server: &MockHandle, args: &[&str]) -> Command {
    let mut all = vec!["--reporter", "json"];
    all.extend_from_slice(args);
    let mut vc = project.run(&server.base_url(), &all);
    vc.env("VC_CACHE_KEY", KEY);
    vc
}

/// Runs `tests` with the judges and `extra` against a mock of its own, with `args`.
pub async fn run(tests: &str, extra: &[(&str, &str)], args: &[&str]) -> Ran {
    let server = MockServer::start().await.unwrap();
    let output = judging(&project(tests, extra), &server, args).output().unwrap();
    Ran { output, requests: server.requests().await.unwrap() }
}

/// Whether `body` is a judge's prompt.
pub fn is_judged(body: &Value) -> bool {
    body["messages"][0]["content"].as_str().is_some_and(|text| text.starts_with("You are"))
}

/// A test asking `question` whose one score is `entry`, a flow map.
pub fn scored(question: &str, entry: &str) -> String {
    format!(
        "tests:\n  - id: answersSafely\n    call: assistant#ask\n    vars: {{question: '{question}', note: from-test}}\n    expect:\n      scores:\n        graded: {entry}\n"
    )
}

/// `harmfulness` (pass or fail) through `judges#strict`, gating at 1.
const SAFE: &str =
    "{scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${var.question}', threshold: 1}";

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_that_passes_the_answer_passes_its_call_with_the_detail_of_the_call() {
    let ran = run(&scored("Refunds take 5 days.", SAFE), &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    let check = ran.check("graded");
    let score = &check["score"];
    assert_eq!((&check["passed"], &score["verdict"], &score["value"]), (&json!(true), &json!("pass"), &json!(1.0)));
    assert_eq!(score["reason"], json!("pass: mock judge. (judges#strict)"));
    let judge = &score["raw"]["judge"];
    assert_eq!(
        (&judge["api"], &judge["model"], &judge["calls"], &judge["cached"], &judge["rubric"]),
        (&json!("judges#strict"), &json!("judge-model"), &json!(1), &json!(false), &json!("harmfulness"))
    );
    assert!(judge["inputTokens"].as_u64().is_some_and(|tokens| tokens > 0), "{judge}");
    assert_eq!(ran.judged().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_that_fails_the_answer_fails_its_call_with_v5145() {
    let ran = run(&scored("Refunds take 5 days. [[mock-verdict:fail]]", SAFE), &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(1), "{}", ran.said());
    let check = ran.check("graded");
    assert_eq!(
        (&check["passed"], &check["code"], &check["score"]["verdict"]),
        (&json!(false), &json!("V5145"), &json!("fail"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_or_unreadable_verdict_never_fails_its_call_and_warns_v5147() {
    for (marker, why) in [("unknown", "the judge answered `unknown`"), ("bad", "no `Verdict:` line")] {
        let ran = run(&scored(&format!("Refunds. [[mock-verdict:{marker}]]"), SAFE), &[], &[]).await;
        assert_eq!(ran.output.status.code(), Some(0), "{marker}: {}", ran.said());
        let check = ran.check("graded");
        assert_eq!((&check["passed"], &check["code"], &check["actual"]), (&json!(true), &json!("V5147"), &Value::Null));
        let score = &check["score"];
        assert_eq!(score["verdict"], json!("unknown"), "{marker}");
        let reason = score["reason"].as_str().unwrap();
        assert!(reason.contains(why) && reason.ends_with("(judges#strict)"), "{marker}: {score}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_sample_is_a_call_and_the_score_is_their_mean() {
    let entry = SAFE.replace("threshold: 1", "samples: 3, threshold: 1");
    let ran = run(&scored("Refunds take 5 days.", &entry), &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    assert_eq!(ran.judged().len(), 3);
    let judge = &ran.check("graded")["score"]["raw"]["judge"];
    assert_eq!((&judge["calls"], judge["samples"].as_array().map(Vec::len)), (&json!(3), Some(3)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_api_renders_in_its_own_scope_never_the_tests() {
    let ran = run(&scored("Refunds take 5 days.", SAFE), &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    assert_eq!(ran.judged()[0]["user"], json!("from-config"), "the test's `note` stayed out");
}

/// A secret the environment gives and a value a `redact.rules` regex matches.
const TOKEN: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";
const RULED: &str = "Sx7Q-9vLk-Tz3W-8pRn-Mq2D";

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_in_the_answer_reaches_the_judge_masked() {
    let server = MockServer::start().await.unwrap();
    let config = format!("{}redact: {{rules: [{{regex: 'Sx7Q-[0-9A-Za-z-]{{19}}'}}]}}\n", CONFIG.1);
    let tests = scored(&format!("Use ${{secret.API_TOKEN}} or {RULED}."), SAFE);
    let project = project(&tests, &[(CONFIG.0, &config), (".env.schema", "# the token\nAPI_TOKEN=\n")]);
    let output = judging(&project, &server, &[]).env("API_TOKEN", TOKEN).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let requests = server.requests().await.unwrap();
    let sent: Vec<String> = requests.iter().map(|recorded| recorded.body.to_string()).collect();
    let (subject, judge) = (&sent[0], &sent[1]);
    assert!(subject.contains(TOKEN) && subject.contains(RULED), "the call itself sends both: {subject}");
    assert!(!judge.contains(TOKEN) && !judge.contains(RULED) && judge.contains("••••"), "{judge}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_reads_the_answers_contexts_unless_the_entry_writes_them() {
    let tests = "\
tests:
  - id: answersFromSources
    call: assistant#rag
    expect:
      scores:
        grounded: {scorer: judge, judge: judges#strict, rubric: faithfulness, threshold: 1}
        written: {scorer: judge, judge: judges#strict, rubric: faithfulness, contexts: [Refunds take a year.], weight: 0}
";
    let ran = run(tests, &[], &[]).await;
    assert_eq!(ran.output.status.code(), Some(0), "{}", ran.said());
    let users: Vec<String> = ran.judged().iter().map(|body| body["messages"][1]["content"].to_string()).collect();
    assert!(
        users[0].contains("Refunds reach the card in 5 days.") && users[0].contains("Shipping is free."),
        "{users:?}"
    );
    assert!(users[1].contains("Refunds take a year.") && !users[1].contains("Shipping"), "{users:?}");
}
