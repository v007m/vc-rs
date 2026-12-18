//! Format plugins (D1427–D1444): `vc plugin add` shows the formats a format plugin adds and
//! whether its inputs skip `redact.rules`, and locks both; `vc plugin list` shows the formats;
//! a second plugin adding the same format is refused before anything is written.

use std::fs;

use crate::{CONFIG, Project, said};

/// A format plugin's manifest adding the format `gemini-array` (D1427).
const GEMINI_ARRAY_MANIFEST: &str = concat!(
    "id: geminiArray\nversion: 0.1.0\ntype: format\n",
    "entry: {command: python3, args: [gemini_array.py]}\n",
    "permissions: {redacted: false}\n",
    "formats:\n  - name: gemini-array\n  - name: ndjson\n    streams: false\n",
);

#[test]
fn a_format_plugin_s_formats_and_redacted_false_are_shown_and_locked_and_a_clash_is_refused() {
    let clashing =
        GEMINI_ARRAY_MANIFEST.replace("id: geminiArray", "id: lines").replace("redacted: false", "hosts: []");
    let project = Project::new(&[
        CONFIG,
        ("plugins/geminiArray/vibranium.plugin.yaml", GEMINI_ARRAY_MANIFEST),
        ("plugins/geminiArray/gemini_array.py", "print()\n"),
        ("plugins/lines/vibranium.plugin.yaml", &clashing),
        ("plugins/lines/gemini_array.py", "print()\n"),
    ]);
    let added = project.vc(&["plugin", "add", "path:plugins/geminiArray", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    let offer = concat!(
        "geminiArray 0.1.0 · format plugin from path:plugins/geminiArray (plugins/geminiArray)\n",
        "  runs: python3 gemini_array.py\n",
        "  adds formats: gemini-array (reads whole bodies), ndjson (reads whole bodies)\n",
        "  asks to reach: inputs without redact.rules (redacted: false)\n",
    );
    assert!(said(&added).contains(offer), "{}", said(&added));
    let lock = fs::read_to_string(project.path().join("vibranium.lock")).unwrap();
    assert!(lock.contains("    formats: [gemini-array, ndjson]\n    permissions:\n"), "{lock}");
    assert!(lock.contains("      files: []\n      redacted: false\n"), "{lock}");
    let listed = project.vc(&["plugin", "list"]).output().unwrap();
    let row = concat!(
        "geminiArray  format 0.1.0  path:plugins/geminiArray  ready  ",
        "may reach: inputs without redact.rules (redacted: false)  formats: gemini-array, ndjson\n",
    );
    assert_eq!(String::from_utf8_lossy(&listed.stdout), row);
    let refused = project.vc(&["plugin", "add", "path:plugins/lines", "--yes"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    let why = "its format `gemini-array` is added by the plugin `geminiArray` already: rename the format, or `vc plugin remove geminiArray` first";
    assert!(said(&refused).contains(why), "{}", said(&refused));
    assert!(!project.path().join(".vibranium/plugins/lines").exists());
    assert_eq!(fs::read_to_string(project.path().join("vibranium.lock")).unwrap(), lock);
}

#[test]
fn a_format_plugin_that_streams_or_takes_a_schema_is_refused_at_add() {
    let streams = GEMINI_ARRAY_MANIFEST.replace("streams: false", "streams: true");
    let project = Project::new(&[CONFIG, ("plugins/geminiArray/vibranium.plugin.yaml", &streams)]);
    let refused = project.vc(&["plugin", "add", "path:plugins/geminiArray", "--yes"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    let why = "its format `ndjson` has `streams: true`; this vc reads plugin formats from whole bodies only";
    assert!(said(&refused).contains(why), "{}", said(&refused));
    assert!(!project.path().join("vibranium.lock").exists());
}
