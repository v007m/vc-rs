use std::fs;

use vc_compiler::{PluginFormats, TypeState};
use vc_diagnostics::Code;
use vc_interfaces::PluginStderr;

use crate::Engine;
use crate::sample::{checked_codes as checked, plugin_engine};

const CONFIG: &str = "syntaxVersion: 2\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: geminiArray\n    source: path:geminiArray\n";

const MANIFEST: &str = concat!(
    "id: geminiArray\nversion: 0.1.0\ntype: format\n",
    "entry: {command: python3, args: [gemini_array.py]}\n",
    "formats:\n  - name: gemini-array\n  - name: ndjson\n",
);

const API: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {format: gemini-array, price: gemini-2.5-flash}\n";

/// A project with a format plugin in `geminiArray/`, the `chat` api read with it, and its engine.
fn project() -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(dir.path().join("geminiArray")).unwrap();
    fs::write(dir.path().join("geminiArray/vibranium.plugin.yaml"), MANIFEST).unwrap();
    fs::write(dir.path().join("geminiArray/gemini_array.py"), "print()\n").unwrap();
    fs::create_dir_all(dir.path().join("services/chat")).unwrap();
    fs::write(dir.path().join("services/chat/chat.api.yaml"), API).unwrap();
    let engine = plugin_engine(dir.path(), PluginStderr::Inherit);
    (dir, engine)
}

fn added(engine: &Engine) {
    let offer = engine.plugin_fetch("path:geminiArray").unwrap();
    engine.write(&engine.plugin_approve(&offer).unwrap()).unwrap();
}

fn formats(engine: &Engine) -> (PluginFormats, Vec<String>) {
    let found = engine.discover().unwrap();
    let mut notices = Vec::new();
    let added = engine.plugins_added(&found.files, &mut notices);
    (added.formats, notices)
}

#[test]
fn a_format_is_unknown_until_its_plugin_is_added_and_then_resolves() {
    let (_dir, engine) = project();
    assert!(formats(&engine).0.is_empty());
    assert_eq!(checked(&engine), [Code::V2302], "a format no approved plugin adds");
    added(&engine);
    let (formats, notices) = formats(&engine);
    assert_eq!(formats.keys().collect::<Vec<_>>(), ["gemini-array", "ndjson"]);
    let reader = &formats["gemini-array"];
    assert_eq!((reader.plugin.as_str(), &reader.state), ("geminiArray", &TypeState::Ready));
    assert!(notices.is_empty(), "{notices:?}");
    assert_eq!(checked(&engine), Vec::<Code>::new());
    let (program, _) = engine.program().unwrap();
    let spec = program.apis.values().find_map(|api| api.ai.clone()).unwrap();
    assert_eq!(spec.plugin.map(|plugin| plugin.plugin), Some("geminiArray".to_owned()));
}

#[test]
fn a_format_whose_plugin_is_not_installed_still_resolves_and_a_built_in_name_is_dropped_with_a_notice() {
    let (dir, engine) = project();
    added(&engine);
    fs::rename(dir.path().join(".vibranium"), dir.path().join("elsewhere")).unwrap();
    let (gone, _) = formats(&engine);
    assert_eq!(gone["gemini-array"].state, TypeState::NotInstalled);
    assert!(!checked(&engine).contains(&Code::V2302), "no V2302 on a clone where it is not installed");
    let lock = dir.path().join("vibranium.lock");
    let text = fs::read_to_string(&lock).unwrap();
    assert!(text.contains("formats: [gemini-array, ndjson]"), "{text}");
    fs::write(&lock, text.replace("formats: [gemini-array, ndjson]", "formats: [gemini-array, openai-chat, plugin]"))
        .unwrap();
    let (kept, notices) = formats(&engine);
    assert_eq!(kept.keys().collect::<Vec<_>>(), ["gemini-array"]);
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(
        notices[0].contains("the format `openai-chat`, a built-in format's name; the built-in is used"),
        "{notices:?}"
    );
}

#[test]
fn the_first_of_two_plugins_adding_one_format_is_kept() {
    let (dir, engine) = project();
    added(&engine);
    let lock = dir.path().join("vibranium.lock");
    let text = fs::read_to_string(&lock).unwrap();
    let second = text.replace("  - id: geminiArray", "  - id: zlines").replace("path:geminiArray", "path:zlines");
    let entry = second.split_once("plugins:\n").unwrap().1;
    fs::write(&lock, format!("{text}{entry}")).unwrap();
    let (formats, _) = formats(&engine);
    assert_eq!(formats["gemini-array"].plugin, "geminiArray");
}
