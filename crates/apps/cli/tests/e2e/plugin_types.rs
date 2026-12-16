//! `vc check` reads the api types an executor plugin adds (D1165): a type no plugin adds is
//! V2302 with the help to add one, an added type's block is checked against its plugin's schema
//! (V2326), and a type whose plugin a run cannot use is a V5120 warning at its `type`.

use std::fs;

use crate::{CONFIG, Project, said};

const KV_MANIFEST: &str = concat!(
    "id: kv\nversion: 0.1.0\ntype: executor\n",
    "entry: {command: python3, args: [kv.py]}\n",
    "types:\n  - name: kv\n    schema:\n      type: object\n      required: [op, key]\n",
    "      properties: {op: {enum: [get, put, delete]}, key: {type: string}}\n",
);

const STORE: &str = "services/store/store.api.yaml";

/// An api of the type `kv` whose operation is `op`.
fn store(op: &str) -> String {
    format!("type: kv\napis:\n  - id: readsCart\n    kv: {{op: {op}, key: cart}}\n")
}

/// `vc check`'s exit code and what it said.
fn checked(project: &Project) -> (Option<i32>, String) {
    let output = project.vc(&["check"]).output().unwrap();
    (output.status.code(), said(&output))
}

/// `vc check` exits `code` and says each of `wanted`.
fn says(project: &Project, code: i32, wanted: &[&str]) -> String {
    let (exit, said) = checked(project);
    assert_eq!(exit, Some(code), "{said}");
    for part in wanted {
        assert!(said.contains(part), "{part}: {said}");
    }
    said
}

#[test]
fn check_knows_a_plugin_type_once_it_is_added_checks_its_block_and_warns_when_a_run_cannot_use_it() {
    let project = Project::new(&[
        CONFIG,
        ("plugins/kv/vibranium.plugin.yaml", KV_MANIFEST),
        ("plugins/kv/kv.py", "print()\n"),
        (STORE, &store("drop")),
    ]);
    says(&project, 2, &["error[V2302]", "a plugin type needs `vc plugin add <source>`"]);
    let added = project.vc(&["plugin", "add", "path:plugins/kv", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    let fit = "the `kv` block does not fit plugin `kv`'s schema at `/op`";
    let found = says(&project, 2, &["error[V2326]", fit]);
    assert!(!found.contains("V2302"), "{found}");
    project.write(STORE, &store("get"));
    let clean = says(&project, 0, &[]);
    assert!(!clean.contains("warning["), "{clean}");
    project.write(CONFIG.0, CONFIG.1);
    let why = "a run cannot use plugin `kv`, which adds type `kv`: not listed in `plugins:` in vibranium.config.yaml";
    says(&project, 0, &["warning[V5120]", why]);
    assert!(fs::read_to_string(project.path().join("vibranium.lock")).unwrap().contains("types: [kv]"));
}
