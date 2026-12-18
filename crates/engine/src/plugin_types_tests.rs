use std::fs;
use std::path::Path;

use serde_json::json;
use vc_compiler::TypeState;
use vc_interfaces::PluginStderr;

use crate::Engine;
use crate::sample::plugin_engine;

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";

const MANIFEST: &str = concat!(
    "id: kv\nversion: 0.1.0\ntype: executor\n",
    "entry: {command: python3, args: [kv.py]}\n",
    "permissions: {secrets: [kvToken]}\n",
    "types:\n  - name: kv\n    schema: {type: object, required: [op]}\n",
);

/// A project with an executor plugin in `kv/` that adds the type `kv`, and its engine.
fn project() -> (tempfile::TempDir, Engine) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("vibranium.config.yaml"), CONFIG).unwrap();
    fs::create_dir_all(dir.path().join("kv")).unwrap();
    fs::write(dir.path().join("kv/vibranium.plugin.yaml"), MANIFEST).unwrap();
    fs::write(dir.path().join("kv/kv.py"), "print()\n").unwrap();
    let engine = plugin_engine(dir.path(), PluginStderr::Inherit);
    (dir, engine)
}

fn added(engine: &Engine) {
    let offer = engine.plugin_fetch("path:kv").unwrap();
    engine.write(&engine.plugin_approve(&offer).unwrap()).unwrap();
}

/// The state the compile sees for the type `kv`, when it sees one.
fn kv_state(engine: &Engine) -> Option<TypeState> {
    let found = engine.discover().unwrap();
    engine.plugins_added(&found.files, &mut Vec::new()).types.remove("kv").map(|added| added.state)
}

fn unlist(dir: &Path) {
    fs::write(dir.join("vibranium.config.yaml"), CONFIG).unwrap();
}

#[test]
fn a_type_is_unknown_until_its_plugin_is_added_and_then_carries_its_schema_and_secrets() {
    let (_dir, engine) = project();
    assert_eq!(kv_state(&engine), None);
    added(&engine);
    let found = engine.discover().unwrap();
    let types = engine.plugins_added(&found.files, &mut Vec::new()).types;
    let kv = &types["kv"];
    assert_eq!((kv.plugin.as_str(), &kv.state), ("kv", &TypeState::Ready));
    assert_eq!(kv.schema, Some(json!({"type": "object", "required": ["op"]})));
    assert_eq!(kv.secrets, ["kvToken"]);
}

#[test]
fn a_plugin_the_config_does_not_list_or_that_is_not_installed_makes_its_type_not_ready() {
    let (dir, engine) = project();
    added(&engine);
    fs::rename(dir.path().join(".vibranium"), dir.path().join("elsewhere")).unwrap();
    assert_eq!(kv_state(&engine), Some(TypeState::NotInstalled));
    fs::rename(dir.path().join("elsewhere"), dir.path().join(".vibranium")).unwrap();
    unlist(dir.path());
    let unlisted = TypeState::NotAllowed("not listed in `plugins:` in vibranium.config.yaml".into());
    assert_eq!(kv_state(&engine), Some(unlisted));
}

#[test]
fn a_lock_that_cannot_be_read_adds_no_types() {
    let (dir, engine) = project();
    added(&engine);
    fs::write(dir.path().join("vibranium.lock"), "not: [a lock\n").unwrap();
    assert_eq!(kv_state(&engine), None);
}
