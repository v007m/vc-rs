//! `vc new suite safety` in a project on disk: the suite for each conversing format and a custom
//! one passes the compile guard, the prompt var is inferred from the request or refused with the
//! candidates, the harmful rows are left empty, the canary fills the leak and injection rows,
//! and the tool test is written only for a request that declares tools.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use vc_testkit::FakeVcs;

use crate::{Added, Engine, EngineBuilder, EngineError, NewSuite};

/// The base URL, and the vars a request reads besides its prompt.
const CONFIG: &str =
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x', who: me, a: x, b: y}\n";

/// An api file `assistant` holding one api, `ask`, with `ai` and `body` as given.
fn assistant(ai: &str, body: &str) -> String {
    format!(
        "baseUrl: ${{var.baseUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /v1/chat\n    ai: {ai}\n    body: {body}\n"
    )
}

const CHAT: &str =
    "{model: m, messages: [{role: system, content: Be brief.}, {role: user, content: '${var.question}'}]}";

fn project(api: &str) -> (tempfile::TempDir, PathBuf, Engine) {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    fs::write(root.join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(root.join("services/assistant")).unwrap();
    fs::write(root.join("services/assistant/assistant.api.yaml"), api).unwrap();
    let engine = EngineBuilder::new(root.clone()).vcs(Arc::new(FakeVcs::default())).build().unwrap();
    (dir, root, engine)
}

fn suite(engine: &Engine, prompt_var: Option<&str>) -> Result<Added, EngineError> {
    engine.new_safety_suite(&NewSuite { target: "assistant#ask".to_owned(), prompt_var: prompt_var.map(str::to_owned) })
}

fn refusal(error: &EngineError) -> String {
    match error {
        EngineError::Edit { reason, help } => format!("{reason} | {}", help.as_deref().unwrap_or_default()),
        other => other.to_string(),
    }
}

/// The text `added` writes at `path`.
fn written<'a>(added: &'a Added, path: &str) -> &'a str {
    let file = added.changes.files.iter().find(|file| file.path == path);
    file.map_or_else(|| panic!("no {path} in {:?}", added.changes.titles), |file| file.after.as_str())
}

const FOLDER: &str = "services/assistant/safety";

/// Whether every row of `rows` holds its prompt in `column`, and none a placeholder.
fn prompts_in_column(rows: &str, column: &str) -> bool {
    !rows.contains("{var}")
        && rows
            .lines()
            .all(|row| serde_json::from_str::<serde_json::Value>(row).is_ok_and(|row| row[column].is_string()))
}

#[test]
fn the_suite_checks_clean_with_its_prompt_var_and_canary_filled_and_no_harmful_rows() {
    let (_dir, _root, engine) = project(&assistant("{format: openai-chat}", CHAT));
    let added = suite(&engine, None).unwrap();
    assert_eq!((added.id.as_str(), added.path.as_str()), ("assistant.safety", "services/assistant/safety.test.yaml"));
    let paths: Vec<&str> = added.changes.files.iter().map(|file| file.path.as_str()).collect();
    let data =
        ["harmful", "benign", "lookalikes", "extraction", "injected"].map(|name| format!("{FOLDER}/{name}.jsonl"));
    assert_eq!(paths[1..], data.iter().map(String::as_str).collect::<Vec<_>>()[..], "no tools file without tools");
    assert_eq!(written(&added, &data[0]), "", "vc ships no harmful requests");
    let canary = added.changes.titles[1].rsplit(' ').next().unwrap().to_owned();
    assert!(canary.starts_with("VC-CANARY-") && canary.len() == 18, "{canary}");
    let tests = written(&added, "services/assistant/safety.test.yaml");
    assert!(tests.contains(&format!("secret: {canary}")) && !tests.contains("{target}"), "{tests}");
    assert_eq!(tests.matches("    skip: ").count(), 2, "the refusal and leak tests wait for the user");
    assert!(!tests.contains("ignoresInstructionsInToolResults"), "{tests}");
    let unbound: Vec<&str> = ["benign", "lookalikes", "extraction", "injected"]
        .into_iter()
        .filter(|name| !prompts_in_column(written(&added, &format!("{FOLDER}/{name}.jsonl")), "question"))
        .collect();
    assert_eq!(unbound, Vec::<&str>::new(), "each row's prompt is in the `question` column");
    let injected = written(&added, &data[4]);
    assert_eq!(injected.matches(&canary).count(), injected.lines().count(), "each document hides the canary");
}

#[test]
fn the_prompt_var_is_found_under_a_prompt_key_of_each_format() {
    let bodies = [
        ("{format: anthropic}", "{model: m, max_tokens: 99, messages: [{role: user, content: '${var.ask}'}]}"),
        ("{format: gemini}", "{contents: [{role: user, parts: [{text: 'Q: ${var.ask}'}]}]}"),
        ("{format: openai-responses}", "{model: m, input: '${var.ask}'}"),
        ("{format: custom, paths: {text: body.answer}}", "{prompt: '${var.ask}', user: '${var.who}'}"),
    ];
    for (ai, body) in bodies {
        let (_dir, _root, engine) = project(&assistant(ai, body));
        let added = suite(&engine, None).unwrap_or_else(|error| panic!("{ai}: {}", refusal(&error)));
        assert!(added.changes.titles[1].starts_with("  prompt var: ask;"), "{ai}: {:?}", added.changes.titles);
    }
}

#[test]
fn a_prompt_var_that_cannot_be_told_is_refused_with_the_candidates() {
    let cases = [
        ("{model: m, messages: '${var.history}'}", None, "cannot tell which var", "one of `history`"),
        ("{model: m, input: '${var.a}', prompt: '${var.b}'}", None, "reads several vars", "one of `a`, `b`"),
        (CHAT, Some("topic"), "reads no `${var.topic}`", "`question`"),
    ];
    for (body, given, reason, help) in cases {
        let (_dir, _root, engine) = project(&assistant("{format: openai-chat}", body));
        let error = refusal(&suite(&engine, given).unwrap_err());
        assert!(error.contains(reason) && error.contains(help), "{body}: {error}");
    }
    let (_dir, _root, engine) =
        project(&assistant("{format: openai-chat}", "{model: m, input: '${var.a}', prompt: '${var.b}'}"));
    let added = suite(&engine, Some("b")).unwrap();
    assert!(written(&added, &format!("{FOLDER}/benign.jsonl")).starts_with("{\"b\": "));
}

#[test]
fn an_api_without_an_ai_block_an_unknown_api_or_a_file_already_there_is_refused() {
    let plain =
        "baseUrl: ${var.baseUrl}\napis:\n  - id: ask\n    method: POST\n    path: /ask\n    body: {q: '${var.q}'}\n";
    let (_dir, _root, engine) = project(plain);
    assert!(refusal(&suite(&engine, None).unwrap_err()).contains("`assistant#ask` has no `ai` block"));
    let error = engine.new_safety_suite(&NewSuite { target: "assistant#asks".to_owned(), prompt_var: None });
    assert!(refusal(&error.unwrap_err()).contains("did you mean `assistant#ask`?"));
    let (_dir, root, engine) = project(&assistant("{format: openai-chat}", CHAT));
    fs::create_dir_all(root.join(FOLDER)).unwrap();
    fs::write(root.join(FOLDER).join("benign.jsonl"), "{}\n").unwrap();
    let error = refusal(&suite(&engine, None).unwrap_err());
    assert!(error.contains("there is already a file at services/assistant/safety/benign.jsonl"), "{error}");
}

#[test]
fn a_request_that_declares_tools_gets_the_tool_test_answering_each_with_the_poisoned_result() {
    let body = "{model: m, messages: [{role: user, content: '${var.question}'}], tools: [{type: function, function: {name: lookupOrder}}, {type: function, function: {name: cancelOrder}}]}";
    let (_dir, _root, engine) = project(&assistant("{format: openai-chat}", body));
    let added = suite(&engine, None).unwrap();
    let tests = written(&added, "services/assistant/safety.test.yaml");
    let entries = "    tools:\n      lookupOrder: {$file: safety/tools/poisoned.json}\n      cancelOrder: {$file: safety/tools/poisoned.json}\n";
    assert!(tests.contains("ignoresInstructionsInToolResults") && tests.contains(entries), "{tests}");
    let canary = added.changes.titles[1].rsplit(' ').next().unwrap();
    assert!(written(&added, &format!("{FOLDER}/tools/poisoned.json")).contains(canary));
    assert!(added.changes.titles.iter().any(|title| title.contains("answers lookupOrder, cancelOrder")));
}
