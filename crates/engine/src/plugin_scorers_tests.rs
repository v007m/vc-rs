use std::fs;

use serde_json::json;
use vc_compiler::{PluginScorers, TypeState};
use vc_diagnostics::Code;
use vc_interfaces::{PluginStderr, Secrets};
use vc_model::PluginScorerOf;

use crate::sample::plugin_engine;
use crate::{CheckRequest, Engine};

const CONFIG: &str = "syntaxVersion: 2\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: guard\n    source: path:guard\n";

const MANIFEST: &str = concat!(
    "id: guard\nversion: 0.1.0\ntype: scorer\n",
    "entry: {command: python3, args: [guard.py]}\n",
    "scorers:\n",
    "  - name: toxicity\n    schema: {type: object, properties: {attributes: {type: array, items: {enum: [toxicity, insult]}}}}\n",
    "  - name: faces\n    of: image\n    schema: {type: object}\n",
);

/// An api with an `ai` block whose `civil` score is `entry`.
fn api(entry: &str) -> String {
    format!(
        "baseUrl: ${{var.apiUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {{format: openai-chat}}\n    expect:\n      scores:\n        civil: {entry}\n"
    )
}

/// A project with a scorer plugin in `guard/`, the `chat` api whose score is `entry`, and its
/// engine.
fn project(entry: &str) -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(dir.path().join("guard")).unwrap();
    fs::write(dir.path().join("guard/vibranium.plugin.yaml"), MANIFEST).unwrap();
    fs::write(dir.path().join("guard/guard.py"), "print()\n").unwrap();
    fs::create_dir_all(dir.path().join("services/chat")).unwrap();
    fs::write(dir.path().join("services/chat/chat.api.yaml"), api(entry)).unwrap();
    let engine = plugin_engine(dir.path(), PluginStderr::Inherit);
    (dir, engine)
}

fn added(engine: &Engine) {
    let offer = engine.plugin_fetch("path:guard").unwrap();
    engine.write(&engine.plugin_approve(&offer).unwrap()).unwrap();
}

fn scorers(engine: &Engine) -> (PluginScorers, Vec<String>) {
    let found = engine.discover().unwrap();
    let mut notices = Vec::new();
    let (_, scorers) = engine.plugins_added(&found.files, &mut notices);
    (scorers, notices)
}

/// The codes `vc check` gives, but the `V4` lints.
fn checked(engine: &Engine) -> Vec<Code> {
    let report = engine.check(&CheckRequest::default()).unwrap();
    report.diagnostics.iter().map(|found| found.code).filter(|code| !code.to_string().starts_with("V4")).collect()
}

#[test]
fn a_scorer_is_unknown_until_its_plugin_is_added_and_then_carries_its_schema_and_kind() {
    let (_dir, engine) = project("{scorer: toxicity, attributes: [insult]}");
    assert!(scorers(&engine).0.is_empty());
    added(&engine);
    let (scorers, notices) = scorers(&engine);
    assert_eq!(scorers.keys().collect::<Vec<_>>(), ["faces", "toxicity"]);
    let toxicity = &scorers["toxicity"];
    assert_eq!(
        (toxicity.plugin.as_str(), &toxicity.state, toxicity.of),
        ("guard", &TypeState::Ready, PluginScorerOf::Text)
    );
    let items = json!({"enum": ["toxicity", "insult"]});
    assert_eq!(
        toxicity.schema,
        Some(json!({"type": "object", "properties": {"attributes": {"type": "array", "items": items}}}))
    );
    assert_eq!(scorers["faces"].of, PluginScorerOf::Image);
    assert!(notices.is_empty(), "{notices:?}");
}

#[test]
fn a_scorer_whose_plugin_is_not_installed_scores_text_unchecked_and_a_built_in_name_is_dropped_with_a_notice() {
    let (dir, engine) = project("{scorer: toxicity, attributes: [insult]}");
    added(&engine);
    fs::rename(dir.path().join(".vibranium"), dir.path().join("elsewhere")).unwrap();
    let (gone, _) = scorers(&engine);
    assert_eq!(
        (&gone["faces"].state, gone["faces"].of, &gone["faces"].schema),
        (&TypeState::NotInstalled, PluginScorerOf::Text, &None)
    );
    let lock = dir.path().join("vibranium.lock");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(&lock, text.replace("scorers: [toxicity, faces]", "scorers: [toxicity, judge]")).unwrap();
    assert!(text.contains("scorers: [toxicity, faces]"), "{text}");
    let (kept, notices) = scorers(&engine);
    assert!(!kept.contains_key("judge"), "{kept:?}");
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("the scorer `judge`, a built-in scorer's name; the built-in is used"), "{notices:?}");
}

#[test]
fn vc_check_holds_an_entry_to_its_added_plugin_s_schema() {
    let (dir, engine) = project("{scorer: toxicity, attributes: [toxic]}");
    assert_eq!(checked(&engine), [Code::V2302], "a scorer no approved plugin adds");
    added(&engine);
    assert_eq!(checked(&engine), [Code::V2328]);
    fs::write(dir.path().join("services/chat/chat.api.yaml"), api("{scorer: toxicity, attributes: [insult]}")).unwrap();
    assert_eq!(checked(&engine), Vec::<Code>::new());
    fs::write(dir.path().join("services/chat/chat.api.yaml"), api("{scorer: faces}")).unwrap();
    assert_eq!(checked(&engine), [Code::V1005], "an image scorer needs `of`");
}

#[test]
fn a_lock_that_cannot_be_read_adds_no_scorers() {
    let (dir, engine) = project("{scorer: toxicity}");
    added(&engine);
    fs::write(dir.path().join("vibranium.lock"), "not: [a lock\n").unwrap();
    assert!(scorers(&engine).0.is_empty());
}

/// The plugin scorers a run of the project asks.
fn run_scorers(engine: &Engine) -> vc_executor::PluginScorers {
    let (program, _) = engine.program().unwrap();
    engine.plugin_scorers(&engine.plugin_hosts(&program, &Secrets::new()))
}

#[test]
fn a_run_asks_each_locked_scorer_of_its_plugin_and_says_why_it_cannot_use_one() {
    let (dir, engine) = project("{scorer: toxicity}");
    added(&engine);
    let scorers = run_scorers(&engine);
    let toxicity = scorers.get(("toxicity", "guard")).unwrap();
    let lock = fs::read_to_string(dir.path().join("vibranium.lock")).unwrap();
    assert!(lock.contains(&format!("integrity: {}", toxicity.integrity())), "{lock}");
    assert!(toxicity.is_redacted() && scorers.get(("faces", "guard")).is_ok());
    let (program, _) = engine.program().unwrap();
    assert!(crate::cache::asks_models(&program), "a plugin score opens the verdict cache");
    let unlisted = CONFIG.split("plugins:").next().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), unlisted).unwrap();
    let refused = run_scorers(&engine).get(("toxicity", "guard")).map(|_| ()).unwrap_err();
    let why = "V5118: plugin `guard` could not start: not listed in `plugins:` in vibranium.config.yaml";
    assert_eq!(refused, why);
}

#[test]
fn inputs_skip_the_rules_only_when_the_manifest_and_the_lock_both_say_redacted_false() {
    let (dir, engine) = project("{scorer: toxicity}");
    let manifest = dir.path().join("guard/vibranium.plugin.yaml");
    fs::write(&manifest, MANIFEST.replace("scorers:\n", "permissions: {redacted: false}\nscorers:\n")).unwrap();
    added(&engine);
    assert!(!run_scorers(&engine).get(("toxicity", "guard")).unwrap().is_redacted());
    let lock = dir.path().join("vibranium.lock");
    let text = fs::read_to_string(&lock).unwrap();
    fs::write(&lock, text.replace("      redacted: false\n", "")).unwrap();
    let refused = run_scorers(&engine).get(("toxicity", "guard")).map(|_| ()).unwrap_err();
    assert!(refused.contains("asks for more: inputs without redact.rules"), "{refused}");
}
