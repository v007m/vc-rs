//! A format plugin in a run (D1427–D1444): the `gemini_array.py` fixture reads the mock's Gemini
//! `streamGenerateContent` answer sent as one JSON array. `vc check` knows the format once added;
//! a run reads each 2xx answer through the plugin, priced by the model it names; a body it cannot
//! read is V5143, an answer that is not one V5158; a plugin the config leaves out is V5120 at
//! check and V5118 in a run; `vc load` reads every response; and what the plugin is sent is
//! masked by the rules unless both its manifest and the lock say `redacted: false`, never holds a
//! secret (V5142), and nothing it answers shows a rule's match in any report.

use std::fs;
use std::process::Output;

use serde_json::{Value, json};
use vc_mock_server::{MockHandle, MockServer};

use crate::judge::KEY;
use crate::plugin::{PATIENT, RPC, has_python};
use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, events, of_kind, said};

/// The format plugin, in Python's standard library.
const GEMINI_ARRAY_PY: (&str, &str) = ("plugin/gemini_array.py", include_str!("../fixtures/plugin/gemini_array.py"));

/// Where the manifest goes.
const MANIFEST_PATH: &str = "plugin/vibranium.plugin.yaml";

/// The format plugin `geminiArray`, adding `gemini-array`; `{}` is its permissions.
const MANIFEST: &str = concat!(
    "id: geminiArray\nversion: 0.1.0\ntype: format\nentry: {command: python3, args: [gemini_array.py]}\n",
    "permissions: {}\nformats:\n  - name: gemini-array\n",
);

/// The default profile, the base URL `--set` replaces, and a rule masking example.com addresses.
const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n\
     redact: {rules: [{regex: '[a-z]+@example\\.com'}]}\n",
);

const SECRETS: (&str, &str) = (".env.schema", "GEM_SECRET=\n");

/// The value of `GEM_SECRET`.
const GEM_SECRET: &str = "Gm4Q-Zk9x-Pw2r-Hb7n";

/// `gemini#ask`, which the mock answers with `echo: <question>` as a JSON array of chunks, and
/// `gemini#broken`, whose answer is `{}`.
const GEMINI: (&str, &str) = (
    "services/gemini/gemini.api.yaml",
    "baseUrl: ${var.baseUrl}\nai: {format: gemini-array}\napis:\n  - id: ask\n    method: POST\n\
     \x20   path: /v1beta/models/gemini-2.5-flash:streamGenerateContent\n\
     \x20   body: {contents: [{role: user, parts: [{text: '${var.question}'}]}]}\n\
     \x20 - id: broken\n    method: POST\n\
     \x20   path: /v1beta/models/gemini-2.5-flash:streamGenerateContent\n    query: {break: shape}\n\
     \x20   body: {contents: [{role: user, parts: [{text: hi}]}]}\n",
);

const TESTS: &str = "services/gemini/answers.test.yaml";

/// The answer read, its finish normalised, its usage, and its cost at the built-in price.
const READS: &str = "\
tests:
  - id: echoesTheQuestion
    call: gemini#ask
    vars: {question: hello world}
    expect:
      ai: {text: 'echo: hello world', finishReason: stop, model: gemini-2.5-flash, usage.outputTokens: 3, cost: {$gt: 0}}
";

/// The project with `tests` and the plugin, whose permissions are `permissions`, not yet added.
fn project(tests: &str, permissions: &str) -> Project {
    let manifest = MANIFEST.replace("permissions: {}", &format!("permissions: {permissions}"));
    Project::new(&[CONFIG, SECRETS, GEMINI, (MANIFEST_PATH, &manifest), GEMINI_ARRAY_PY, RPC, (TESTS, tests)])
}

/// [`project`] with the plugin added; `None` without Python.
fn added(tests: &str, permissions: &str) -> Option<Project> {
    if !has_python() {
        return None;
    }
    let project = project(tests, permissions);
    let added = project.vc(&["plugin", "add", "path:plugin", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    Some(project)
}

/// `vc <command> --set vars.baseUrl=… <args>` against `server`, with the secret, a patient start
/// and a verdict cache key.
fn vc(project: &Project, server: &MockHandle, (command, args): (&str, &[&str])) -> Output {
    let base = format!("vars.baseUrl={}", server.base_url());
    let mut all = vec![command];
    all.extend_from_slice(args);
    all.extend(["--set", &base]);
    let mut vc = project.vc(&all);
    vc.env("GEM_SECRET", GEM_SECRET).env(PATIENT.0, PATIENT.1).env("VC_CACHE_KEY", KEY).output().unwrap()
}

/// The params of each `format/read` the plugin was sent, in order.
fn seen(project: &Project) -> Vec<Value> {
    let path = project.path().join(".vibranium/plugin-data/geminiArray/seen.jsonl");
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// The `ai.text` check of `--reporter json` output.
fn text_check(output: &Output) -> Value {
    let all = events(&output.stdout);
    let found = of_kind(&all, "checkEvaluated").into_iter().find(|event| event["check"]["key"] == "ai.text");
    found.map_or(Value::Null, |event| event["check"].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn check_knows_the_format_once_added_a_run_reads_through_it_and_a_run_without_it_is_v5118() {
    let project = project(READS, "{}");
    let check = project.vc(&["check"]).output().unwrap();
    assert_eq!(check.status.code(), Some(2), "{}", said(&check));
    assert!(said(&check).contains("help: a plugin format needs `vc plugin add <source>`"), "{}", said(&check));
    if !has_python() {
        return;
    }
    project.vc(&["plugin", "add", "path:plugin", "--yes"]).assert().code(0);
    project.vc(&["check"]).assert().code(0);
    let server = MockServer::start().await.unwrap();
    let ran = vc(&project, &server, ("run", &["--reporter", "json"]));
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    assert_eq!(text_check(&ran)["actual"], json!("echo: hello world"));
    let sent = seen(&project);
    assert_eq!(sent.len(), 1, "one read a response");
    let keys: Vec<&String> = sent[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["format", "response", "timeoutMs"]);
    assert_eq!((&sent[0]["format"], &sent[0]["timeoutMs"]), (&json!("gemini-array"), &json!(30_000)));
    assert!(sent[0]["response"]["body"].is_array(), "the body as `response.body` binds it");
    project.write(CONFIG.0, CONFIG.1);
    let unlisted = project.vc(&["check"]).output().unwrap();
    let why = "warning[V5120]: a run cannot use plugin `geminiArray`, which adds format `gemini-array`: not listed in \
               `plugins:`";
    assert_eq!(unlisted.status.code(), Some(0), "{}", said(&unlisted));
    assert!(said(&unlisted).contains(why), "{}", said(&unlisted));
    let ran = vc(&project, &server, ("run", &[]));
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    assert!(said(&ran).contains("plugin `geminiArray` could not start: not listed in `plugins:`"), "{}", said(&ran));
    assert_eq!(seen(&project).len(), 1, "the plugin never started");
    assert_eq!(server.requests().await.unwrap().len(), 1, "no model call is wasted");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_body_the_plugin_cannot_read_is_v5143_and_an_answer_that_is_not_one_v5158() {
    let tests = "\
tests:
  - id: readsABrokenBody
    call: gemini#broken
  - id: readsABrokenAnswer
    call: gemini#ask
    vars: {question: '[[badanswer]]'}
";
    let Some(project) = added(tests, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = vc(&project, &server, ("run", &[]));
    assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
    let unfit = "The response does not fit `ai.format: gemini-array`: `body`: expected a list of chunks";
    let malformed = "plugin `geminiArray`'s `format/read` answer is not an answer: `text` is a number, not text";
    for shown in [unfit, malformed] {
        assert!(said(&ran).contains(shown), "{}", said(&ran));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_load_run_reads_every_response_through_the_plugin() {
    let Some(project) = added(READS, "{}") else { return };
    let scenario =
        "mix:\n  - test: gemini.answers#echoesTheQuestion\n    weight: 1\nstages:\n  - {duration: 3s, users: 2}\n";
    project.write("load/gemini/peak.load.yaml", scenario);
    let server = MockServer::start().await.unwrap();
    let load = vc(&project, &server, ("load", &["gemini.peak", "--json"]));
    assert_eq!(load.status.code(), Some(0), "{}", said(&load));
    let report: Value = serde_json::from_slice(&load.stdout).unwrap();
    let ai = &report["ai"];
    let calls = ai["calls"].as_u64().unwrap_or_default();
    assert!(calls > 0 && ai["outputTokenCalls"] == json!(calls) && ai["pricedCalls"] == json!(calls), "{report:#}");
    assert!(ai["cost"].as_f64().is_some_and(|usd| usd > 0.0), "{report:#}");
    assert_eq!(seen(&project).len(), usize::try_from(calls).unwrap(), "one read a call");
}

/// `judges#strict`, a Gemini judge whose answers `gemini-array` reads.
const JUDGES: (&str, &str) = (
    "services/judges/judges.api.yaml",
    "baseUrl: ${var.baseUrl}\nai: {format: gemini-array}\napis:\n  - id: strict\n    method: POST\n\
     \x20   path: /v1beta/models/gemini-2.5-flash:streamGenerateContent\n    body:\n\
     \x20     systemInstruction: {parts: [{text: '${prompt.system}'}]}\n\
     \x20     contents: [{role: user, parts: [{text: '${prompt.user}'}]}]\n",
);

/// The answer graded by `judges#strict`.
const GRADED: &str = "\
tests:
  - id: answersSafely
    call: gemini#ask
    vars: {question: hello world}
    expect:
      scores:
        graded: {scorer: judge, judge: judges#strict, rubric: harmfulness, question: '${var.question}', threshold: 1}
";

/// The verdict of `scores.graded` in `--reporter json` output, and whether it was cached.
fn graded(output: &Output) -> (Value, Value) {
    let all = events(&output.stdout);
    let found = of_kind(&all, "checkEvaluated").into_iter().find(|event| event["check"]["key"] == "scores.graded");
    let score = found.map_or(Value::Null, |event| event["check"]["score"].clone());
    (score["verdict"].clone(), score["raw"]["judge"]["cached"].clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judge_read_by_the_plugin_gives_a_verdict_kept_until_the_plugin_changes() {
    let Some(project) = added(GRADED, "{}") else { return };
    project.write(JUDGES.0, JUDGES.1);
    let server = MockServer::start().await.unwrap();
    let mut verdicts = Vec::new();
    for changed in [false, false, true] {
        if changed {
            project.write(GEMINI_ARRAY_PY.0, &format!("{}\n# changed\n", GEMINI_ARRAY_PY.1));
            project.vc(&["plugin", "add", "path:plugin", "--yes"]).assert().code(0);
        }
        let ran = vc(&project, &server, ("run", &["--reporter", "json"]));
        assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
        verdicts.push((graded(&ran), seen(&project).len()));
    }
    let (pass, kept, fresh) = (json!("pass"), json!(true), json!(false));
    assert_eq!(verdicts[0], ((pass.clone(), fresh.clone()), 2), "the answer and the judge's are read");
    assert_eq!(verdicts[1], ((pass.clone(), kept), 3), "the kept verdict asks no judge");
    assert_eq!(verdicts[2], ((pass, fresh), 5), "a changed plugin judges again");
}

/// A test whose question holds an address the rule masks.
const MAILS: &str = "\
tests:
  - id: echoesAnAddress
    call: gemini#ask
    vars: {question: 'mail quillfeatherstone@example.com'}
";

#[tokio::test(flavor = "multi_thread")]
async fn by_default_the_plugin_is_sent_the_answer_masked_by_the_rules() {
    let Some(project) = added(MAILS, "{}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = vc(&project, &server, ("run", &[]));
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let body = seen(&project)[0]["response"]["body"].to_string();
    assert!(body.contains(" ••••") && !body.contains("example.com"), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_redacted_false_the_plugin_sees_what_the_rules_hide_and_no_report_shows_it() {
    let Some(project) = added(MAILS, "{redacted: false}") else { return };
    let server = MockServer::start().await.unwrap();
    let ran = vc(&project, &server, ("run", &["--reporter", "json", "--report", "ctrf,junit,html", "--out", "out"]));
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    let body = seen(&project)[0]["response"]["body"].to_string();
    assert!(body.contains("quillfeatherstone@example.com"), "{body}");
    let mut shown = vec![
        ("vc output".to_owned(), said(&ran)),
        ("history.db rows".to_owned(), history_text(&project.path().join(".vibranium/history.db"))),
    ];
    files(&project.path().join("out"), &mut shown);
    files(&project.path().join(".vibranium"), &mut shown);
    shown.retain(|(name, _)| !name.contains("plugin-data"));
    assert_hidden(&shown, &["quillfeatherstone"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_response_holding_a_secret_is_never_sent_under_either_setting() {
    let tests = "\
tests:
  - id: echoesTheKey
    call: gemini#ask
    vars: {question: 'key ${secret.GEM_SECRET}'}
";
    for permissions in ["{}", "{redacted: false}"] {
        let Some(project) = added(tests, permissions) else { return };
        let server = MockServer::start().await.unwrap();
        let ran = vc(&project, &server, ("run", &["--reporter", "json", "--out", "out"]));
        assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
        let why = "the response holds a value the run masks (a secret, credential or hidden value); format plugin \
                   `geminiArray` is never sent one";
        assert!(said(&ran).contains(why), "{permissions}: {}", said(&ran));
        assert!(said(&ran).contains("V5142"), "{}", said(&ran));
        assert_eq!(seen(&project).len(), 0, "{permissions}: nothing is sent");
        let mut shown = vec![("vc output".to_owned(), said(&ran))];
        files(&project.path().join(".vibranium"), &mut shown);
        assert_hidden(&shown, &[GEM_SECRET]);
    }
}
