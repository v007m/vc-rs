//! Scorer plugins (D1395–D1416): `vc plugin add` shows the scorers a scorer plugin adds and
//! whether its inputs skip `redact.rules`, and locks both; `vc plugin list` shows the scorers;
//! a second plugin adding the same scorer is refused before anything is written.

use std::fs;

use crate::{CONFIG, Project, said};

/// A scorer plugin's manifest adding the scorer `toxicity` (D1395).
const TOXICITY_MANIFEST: &str = concat!(
    "id: toxicity\nversion: 0.1.0\ntype: scorer\n",
    "entry: {command: python3, args: [toxicity.py]}\n",
    "permissions: {redacted: false}\n",
    "scorers:\n  - name: toxicity\n    timeout: 5s\n    schema:\n      type: object\n",
    "      properties: {attributes: {type: array, items: {enum: [toxicity, insult]}}}\n",
    "  - name: caption\n    of: image\n    schema: {type: object}\n",
);

#[test]
fn a_scorer_plugin_s_scorers_and_redacted_false_are_shown_and_locked_and_a_clash_is_refused() {
    let clashing = TOXICITY_MANIFEST.replace("id: toxicity", "id: guard").replace("redacted: false", "hosts: []");
    let project = Project::new(&[
        CONFIG,
        ("plugins/toxicity/vibranium.plugin.yaml", TOXICITY_MANIFEST),
        ("plugins/toxicity/toxicity.py", "print()\n"),
        ("plugins/guard/vibranium.plugin.yaml", &clashing),
        ("plugins/guard/toxicity.py", "print()\n"),
    ]);
    let added = project.vc(&["plugin", "add", "path:plugins/toxicity", "--yes"]).output().unwrap();
    assert_eq!(added.status.code(), Some(0), "{}", said(&added));
    let offer = concat!(
        "toxicity 0.1.0 · scorer plugin from path:plugins/toxicity (plugins/toxicity)\n",
        "  runs: python3 toxicity.py\n",
        "  adds scorers: toxicity (scores text), caption (scores image)\n",
        "  asks to reach: inputs without redact.rules (redacted: false)\n",
    );
    assert!(said(&added).contains(offer), "{}", said(&added));
    let lock = fs::read_to_string(project.path().join("vibranium.lock")).unwrap();
    assert!(lock.contains("    scorers: [toxicity, caption]\n    permissions:\n"), "{lock}");
    assert!(lock.contains("      files: []\n      redacted: false\n"), "{lock}");
    let listed = project.vc(&["plugin", "list"]).output().unwrap();
    let row = concat!(
        "toxicity  scorer 0.1.0  path:plugins/toxicity  ready  ",
        "may reach: inputs without redact.rules (redacted: false)  scorers: toxicity, caption\n",
    );
    assert_eq!(String::from_utf8_lossy(&listed.stdout), row);
    let refused = project.vc(&["plugin", "add", "path:plugins/guard", "--yes"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    let why = "its scorer `toxicity` is added by the plugin `toxicity` already: rename the scorer, or `vc plugin remove toxicity` first";
    assert!(said(&refused).contains(why), "{}", said(&refused));
    assert!(!project.path().join(".vibranium/plugins/guard").exists());
    assert_eq!(fs::read_to_string(project.path().join("vibranium.lock")).unwrap(), lock);
}

#[test]
fn a_reporter_plugin_that_asks_for_redacted_false_is_refused() {
    let manifest =
        "id: report\nversion: 1.0.0\ntype: reporter\nentry: {command: python3}\npermissions: {redacted: false}\n";
    let project = Project::new(&[CONFIG, ("plugins/report/vibranium.plugin.yaml", manifest)]);
    let refused = project.vc(&["plugin", "add", "path:plugins/report", "--yes"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    let why = "it is a reporter plugin and sets `permissions.redacted: false`; only a scorer or format plugin's inputs skip redact.rules";
    assert!(said(&refused).contains(why), "{}", said(&refused));
}
