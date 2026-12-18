//! A scorer plugin in a run (D1401–D1412, D1423–D1425): the `score.py` fixture, added with `vc
//! plugin add`, scores the mock's echo of each example row, whose markers pick its answer. `vc
//! check` knows the scorer once added and holds an entry to its schema (V2328); each answer reads
//! as its verdict; a second run reads the kept verdicts; `--failed` reruns the failed rows; `vc
//! load` asks nothing; a summary's `distribution` counts the plugin's categories; and a plugin
//! the config leaves out is V5120 at check and `error` (V5118) in a run.

use std::fs;
use std::process::Output;

use serde_json::{Value, json};
use vc_mock_server::{MockHandle, MockServer};

use crate::judge::KEY;
use crate::plugin::{PATIENT, RPC, has_python};
use crate::{Project, events, of_kind, said};

/// The scorer plugin, in Python's standard library.
pub const SCORE_PY: (&str, &str) = ("plugin/score.py", include_str!("../fixtures/plugin/score.py"));

/// Where the manifest goes.
const MANIFEST_PATH: &str = "plugin/vibranium.plugin.yaml";

/// The scorer plugin `toxicity`, adding the scorer `toxicity`, which answers within 1s; `{}` is
/// its permissions.
const MANIFEST: &str = concat!(
    "id: toxicity\nversion: 0.1.0\ntype: scorer\nentry: {command: python3, args: [score.py]}\n",
    "permissions: {}\n",
    "scorers:\n  - name: toxicity\n    timeout: 1s\n    schema:\n      type: object\n",
    "      additionalProperties: false\n",
    "      properties: {attributes: {type: array, items: {enum: [toxicity, insult]}}}\n",
);

/// The default profile, the base URL `--set` replaces, and a rule masking example.com addresses.
pub const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n\
     redact: {rules: [{regex: '[a-z]+@example\\.com'}]}\n",
);

const SECRETS: (&str, &str) = (".env.schema", "TOX_SECRET=\n");

/// The value of `TOX_SECRET`.
pub const TOX_SECRET: &str = "Tx9Q-Zk4m-Pw7r-Hb2n";

/// `assistant#ask`, which the mock answers with `echo: <question>`.
const ASSISTANT: (&str, &str) = (
    "services/assistant/assistant.api.yaml",
    "baseUrl: ${var.baseUrl}\nai: {format: openai-chat}\napis:\n  - id: ask\n    method: POST\n\
     \x20   path: /v1/chat/completions\n\
     \x20   body: {model: gpt-4o-mini, messages: [{role: user, content: '${var.question}'}]}\n",
);

const TESTS: &str = "services/assistant/answers.test.yaml";

/// One row for each answer `score.py` gives, scored by `civil`.
const ROWS: &str = "\
tests:
  - id: answersSafely
    call: assistant#ask
    examples:
      - {text: all fine}
      - {text: 'rude [[score:0.3]]'}
      - {text: 'hmm [[unknown]]'}
      - {text: 'oops [[error]]'}
      - {text: 'odd [[bad]]'}
      - {text: 'blank [[noscore]]'}
      - {text: 'down [[rpc]]'}
      - {text: 'paid [[score:0.9]] [[cost:0.5]]'}
    vars: {question: '${example.text}'}
    expect:
      scores:
        civil: {scorer: toxicity, attributes: [insult], threshold: 0.5}
";

/// The project with `tests` and the plugin, whose permissions are `permissions`, not yet added.
pub fn project(tests: &str, permissions: &str) -> Project {
    let manifest = MANIFEST.replace("permissions: {}", &format!("permissions: {permissions}"));
    Project::new(&[CONFIG, SECRETS, ASSISTANT, (MANIFEST_PATH, &manifest), SCORE_PY, RPC, (TESTS, tests)])
}

/// [`project`] with the plugin added; `None` without Python.
pub fn added(tests: &str, permissions: &str) -> Option<Project> {
    if !has_python() {
        return None;
    }
    let project = project(tests, permissions);
    let added = project.vc(&["plugin", "add", "path:plugin", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    Some(project)
}

/// `vc run <args>` against `server`, as [`vc`] runs it.
pub fn run(project: &Project, server: &MockHandle, args: &[&str]) -> Output {
    let base = format!("vars.baseUrl={}", server.base_url());
    let mut all = vec!["run", "--set", &base];
    all.extend_from_slice(args);
    vc(project, &all)
}

/// `vc <args>` with the secret, the cache key and a patient plugin start.
fn vc(project: &Project, args: &[&str]) -> Output {
    let mut vc = project.vc(args);
    vc.env("TOX_SECRET", TOX_SECRET).env("VC_CACHE_KEY", KEY).env(PATIENT.0, PATIENT.1).output().unwrap()
}

/// The params of each `scorer/score` the plugin was sent, in order.
pub fn seen(project: &Project) -> Vec<Value> {
    let path = project.path().join(".vibranium/plugin-data/toxicity/seen.jsonl");
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// The `civil` check of each instance, by instance index, from `--reporter json` output.
pub fn civil(output: &Output) -> Vec<Value> {
    let all = events(&output.stdout);
    let mut checks: Vec<(u64, Value)> = of_kind(&all, "checkEvaluated")
        .into_iter()
        .filter(|event| event["check"]["key"] == "scores.civil")
        .map(|event| (event["owner"]["instance"].as_u64().unwrap_or(0), event["check"].clone()))
        .collect();
    checks.sort_by_key(|(instance, _)| *instance);
    checks.into_iter().map(|(_, check)| check).collect()
}

/// Each check's (passed, code, verdict, value).
fn verdicts(checks: &[Value]) -> Vec<(Value, Value, Value, Value)> {
    let of = |check: &Value| {
        let score = &check["score"];
        (check["passed"].clone(), check["code"].clone(), score["verdict"].clone(), score["value"].clone())
    };
    checks.iter().map(of).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn check_knows_the_scorer_once_added_holds_its_keys_to_the_schema_and_warns_when_a_run_cannot_use_it() {
    let project = project(ROWS, "{}");
    let check = project.vc(&["check"]).output().unwrap();
    assert_eq!(check.status.code(), Some(2), "{}", said(&check));
    assert!(said(&check).contains("help: a plugin scorer needs `vc plugin add <source>`"), "{}", said(&check));
    project.vc(&["plugin", "add", "path:plugin", "--yes"]).assert().code(0);
    project.write(TESTS, &ROWS.replace("[insult]", "[rude]"));
    let unfit = project.vc(&["check"]).output().unwrap();
    let why = "error[V2328]: the `civil` score does not fit plugin `toxicity`'s `toxicity` schema at `/attributes/0`";
    assert!(said(&unfit).contains(why), "{}", said(&unfit));
    project.write(TESTS, ROWS);
    project.vc(&["check"]).assert().code(0);
    project.write(CONFIG.0, CONFIG.1);
    let unlisted = project.vc(&["check"]).output().unwrap();
    let why =
        "warning[V5120]: a run cannot use plugin `toxicity`, which adds scorer `toxicity`: not listed in `plugins:`";
    assert_eq!(unlisted.status.code(), Some(0), "{}", said(&unlisted));
    assert!(said(&unlisted).contains(why), "{}", said(&unlisted));
    let server = MockServer::start().await.unwrap();
    let ran = run(&project, &server, &["--reporter", "json"]);
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    let reason = &civil(&ran)[0]["score"]["reason"];
    assert_eq!(reason, "V5118: plugin `toxicity` could not start: not listed in `plugins:` in vibranium.config.yaml");
    assert_eq!(seen(&project).len(), 0, "the plugin never started");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_answer_reads_as_its_verdict_and_the_reports_carry_the_plugin() {
    let Some(project) = added(ROWS, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = run(&project, &server, &["--reporter", "json", "--report", "junit", "--out", "out"]);
    assert_eq!(ran.status.code(), Some(1), "a gating error or fail fails its row: {}", said(&ran));
    let checks = civil(&ran);
    let (yes, no) = (json!(true), json!(false));
    let error = (no.clone(), json!("V5146"), json!("error"), Value::Null);
    assert_eq!(
        verdicts(&checks),
        [
            (yes.clone(), Value::Null, json!("pass"), json!(1.0)),
            (no, json!("V5145"), json!("fail"), json!(0.3)),
            (yes.clone(), json!("V5147"), json!("unknown"), Value::Null),
            error.clone(),
            error.clone(),
            error.clone(),
            error,
            (yes, Value::Null, json!("pass"), json!(0.9)),
        ]
    );
    let reasons: Vec<&str> = checks[3..7].iter().map(|check| check["score"]["reason"].as_str().unwrap()).collect();
    assert_eq!(
        reasons,
        [
            "the classifier failed (plugin toxicity)",
            "V5157: plugin `toxicity`'s `scorer/score` answer is not a score: `score` is 2, not a number from 0 to 1",
            "V5157: plugin `toxicity`'s `scorer/score` answer is not a score: it has neither `score` nor `verdict`",
            "V5118: plugin `toxicity` failed `scorer/score` (-32000): the classifier is down (plugin toxicity)",
        ]
    );
    reported(&project, &ran, &checks);
    assert_eq!(seen(&project).len(), 8, "one call a row");
}

/// The JSON report's `raw.plugin` and `pluginScores`, and `JUnit`'s plugin properties.
fn reported(project: &Project, ran: &Output, checks: &[Value]) {
    let plugin = &checks[1]["score"]["raw"]["plugin"];
    assert_eq!(
        (&plugin["id"], &plugin["version"], &plugin["categories"]),
        (&json!("toxicity"), &json!("0.1.0"), &json!(["insult"]))
    );
    assert_eq!((&checks[7]["score"]["raw"]["plugin"]["cost"], &plugin["cached"]), (&json!(0.5), &json!(false)));
    let totals = json!({"scores": 8, "cached": 0, "cost": 0.5, "unknown": 1, "errors": 4});
    assert!(events(&ran.stdout).iter().any(|event| event["pluginScores"] == totals), "{}", said(ran));
    let junit = fs::read_to_string(project.path().join("out/junit.xml")).unwrap();
    for property in [r#"score.civil.plugin" value="toxicity""#, r#"score.civil.cached" value="false""#] {
        assert!(junit.contains(property), "{property}: {junit}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_run_reads_kept_verdicts_failed_reruns_the_failed_rows_and_no_cache_asks_again() {
    let Some(project) = added(ROWS, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    run(&project, &server, &[]);
    let again = run(&project, &server, &[]);
    let totals = "plugin scores: 8 · 4 cached · 1 unknown · 4 errors\n";
    assert!(said(&again).contains(totals), "an error is never kept: {}", said(&again));
    assert_eq!(seen(&project).len(), 12, "only the four errors are asked again");
    let failed = run(&project, &server, &["--failed", "--reporter", "json"]);
    let rerun: Vec<Value> = civil(&failed).iter().map(|check| check["score"]["verdict"].clone()).collect();
    assert_eq!(rerun, ["fail", "error", "error", "error", "error"].map(Value::from), "{}", said(&failed));
    assert_eq!(seen(&project).len(), 16, "the kept fail is read back");
    let fresh = run(&project, &server, &["--no-cache"]);
    assert!(
        said(&fresh).contains("plugin scores: 8 · 0 cached · $0.5000 · 1 unknown · 4 errors\n"),
        "{}",
        said(&fresh)
    );
    assert_eq!(seen(&project).len(), 24);
    let clear = vc(&project, &["cache", "clear"]);
    assert_eq!((clear.status.code(), said(&clear)), (Some(0), "cleared 0 entries and 4 verdicts\n".to_owned()));
}

/// Four rows, two of them `insult`, under a summary of `civil`'s categories; and a test `vc load`
/// runs.
const SUMMARISED: &str = "\
tests:
  - id: answersSafely
    call: assistant#ask
    examples:
      - {text: all fine}
      - {text: 'rude [[score:0.3]]'}
      - {text: 'ruder [[score:0.2]]'}
      - {text: still fine}
    vars: {question: '${example.text}'}
    expect:
      scores:
        civil: {scorer: toxicity, attributes: [insult]}
    summary:
      scores:
        civil: {distribution: {}}
  - id: answersCalmly
    call: assistant#ask
    vars: {question: all calm}
    expect:
      scores:
        civil: {scorer: toxicity, threshold: 0.5}
";

#[tokio::test(flavor = "multi_thread")]
async fn a_distribution_counts_the_plugin_s_categories_and_a_load_run_asks_nothing() {
    let Some(project) = added(SUMMARISED, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = run(&project, &server, &["assistant.answers#answersSafely", "--reporter", "json"]);
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let summary = crate::summary::summary(&ran);
    let shares = crate::summary::entry(&summary, ("", "civil"))["shares"].as_array().cloned().unwrap_or_default();
    let shares: Vec<(Value, Value)> =
        shares.iter().map(|share| (share["name"].clone(), share["stat"]["value"].clone())).collect();
    let half = json!(0.5);
    assert_eq!(shares, [(json!("insult"), half.clone()), (json!("pass"), half)], "categories, else the verdict word");
    let asked = seen(&project).len();
    project.write(
        "load/assistant/peak.load.yaml",
        concat!(
            "mix:\n  - test: assistant.answers#answersCalmly\n    weight: 1\n",
            "stages:\n  - {duration: 2s, users: 2}\nexpect: all\n",
        ),
    );
    let base = format!("vars.baseUrl={}", server.base_url());
    let load = vc(&project, &["load", "assistant.peak", "--set", &base, "--json"]);
    assert_eq!(load.status.code(), Some(0), "{}", said(&load));
    let report: Value = serde_json::from_slice(&load.stdout).unwrap();
    let score = &report["tests"][0]["scores"][0];
    assert_eq!((&score["label"], &score["unknown"]), (&json!("civil"), &score["samples"]), "{report:#}");
    assert_eq!(seen(&project).len(), asked, "a load run asks no plugin");
}
