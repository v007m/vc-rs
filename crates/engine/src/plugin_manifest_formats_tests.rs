use vc_interfaces::{PluginFormat, PluginPermissions};

use super::clash;
use crate::plugin_lock::Locked;
use crate::plugin_manifest::manifest;

/// A format plugin's manifest with `formats` as written.
fn format(formats: &str) -> String {
    format!(
        "id: geminiArray\nversion: 0.1.0\ntype: format\nentry: {{command: python3, args: [gemini_array.py]}}\n{formats}"
    )
}

/// The refusal for a manifest of `geminiArray` whose one format is `item`.
fn one(item: &str) -> String {
    manifest(&format(&format!("formats:\n  - {item}\n"))).unwrap_err()
}

fn named(names: &[&str]) -> Vec<PluginFormat> {
    names.iter().map(|name| PluginFormat { name: (*name).to_owned() }).collect()
}

#[test]
fn a_format_plugin_lists_its_formats_by_name() {
    let read = manifest(&format("formats:\n  - name: gemini-array\n  - name: geminiarray\n")).unwrap();
    assert_eq!(read.formats, named(&["gemini-array", "geminiarray"]));
    assert_eq!((read.types.len(), read.scorers.len()), (0, 0));
    let reserved = format("formats:\n  - {name: ndjson, streams: false, converses: false}\n");
    assert_eq!(manifest(&reserved).unwrap().formats, named(&["ndjson"]), "`false` is what this vc does");
}

#[test]
fn a_format_plugin_lists_at_least_one_format_and_no_other_kind_lists_any() {
    assert_eq!(manifest(&format("")).unwrap_err(), "a format plugin lists no `formats`");
    assert_eq!(manifest(&format("formats: []\n")).unwrap_err(), "a format plugin lists no `formats`");
    assert_eq!(manifest(&format("formats: {name: x}\n")).unwrap_err(), "`formats` is a map, not a list");
    let scorer = "id: guard\nversion: 1\ntype: scorer\nentry: {command: x}\nscorers: [{name: guard, schema: {}}]\n";
    assert_eq!(
        manifest(&format!("{scorer}formats: [{{name: x}}]\n")).unwrap_err(),
        "it is a scorer plugin and lists `formats`; only a format plugin adds formats"
    );
    let executor = "id: kv\nversion: 1\ntype: executor\nentry: {command: x}\n";
    assert_eq!(
        manifest(&format!("{executor}formats: [{{name: x}}]\n")).unwrap_err(),
        "it is an executor plugin and lists `formats`; only a format plugin adds formats"
    );
}

#[test]
fn a_format_name_is_a_lowercase_word_no_built_in_format_and_not_plugin() {
    assert_eq!(
        one("{name: Gemini_Array}"),
        "its format `Gemini_Array` is not a lowercase word with dashes, such as `gemini-array`"
    );
    assert_eq!(one("{name: openai-chat}"), "its format `openai-chat` is a built-in format");
    assert_eq!(one("{name: custom}"), "its format `custom` is a built-in format");
    assert_eq!(one("{name: plugin}"), "its format `plugin` is a name vc keeps for plugin formats");
    assert_eq!(one("{streams: false}"), "a `formats` item has no `name`");
    let twice = manifest(&format("formats:\n  - name: ndjson\n  - name: ndjson\n")).unwrap_err();
    assert_eq!(twice, "it lists the format `ndjson` twice");
    let own = format("formats: [{name: geminiarray}]\n").replace("geminiArray", "geminiarray");
    assert_eq!(manifest(&own).unwrap().formats, named(&["geminiarray"]), "a format may share its plugin's ID");
}

#[test]
fn streams_converses_and_schema_are_refused() {
    assert_eq!(
        one("{name: ndjson, streams: true}"),
        "its format `ndjson` has `streams: true`; this vc reads plugin formats from whole bodies only"
    );
    assert_eq!(
        one("{name: ndjson, converses: true}"),
        "its format `ndjson` has `converses: true`; this vc reads plugin formats from whole bodies only"
    );
    assert_eq!(
        one("{name: ndjson, streams: yes-please}"),
        "its format `ndjson` has `streams: yes-please`, not true or false"
    );
    assert_eq!(
        one("{name: ndjson, schema: {type: object}}"),
        "its format `ndjson` has `schema`; a format takes no keys of its own: add a format per variant, or read settings from `plugins[].config`"
    );
}

#[test]
fn a_format_plugin_may_set_redacted_false_as_a_scorer_plugin_may() {
    let unredacted = format!("{}permissions: {{redacted: false}}\n", format("formats: [{name: ndjson}]\n"));
    assert!(!manifest(&unredacted).unwrap().permissions.redacted, "Q1 = C: a format plugin may opt out (D1434)");
    assert!(manifest(&format("formats: [{name: ndjson}]\n")).unwrap().permissions.redacted, "rules apply by default");
    let reporter = "id: report\nversion: 1\ntype: reporter\nentry: {command: x}\n";
    let refused = manifest(&format!("{reporter}permissions: {{redacted: false}}\n")).unwrap_err();
    assert_eq!(
        refused,
        "it is a reporter plugin and sets `permissions.redacted: false`; only a scorer or format plugin's inputs skip redact.rules"
    );
}

fn locked(id: &str, formats: &[&str]) -> Locked {
    Locked {
        id: id.to_owned(),
        source: format!("path:plugins/{id}"),
        resolved: format!("plugins/{id}"),
        integrity: "blake3-abc".to_owned(),
        types: Vec::new(),
        scorers: Vec::new(),
        formats: formats.iter().map(|name| (*name).to_owned()).collect(),
        permissions: PluginPermissions::default(),
    }
}

#[test]
fn a_format_another_plugin_adds_is_refused_but_the_plugin_s_own_again_is_not() {
    let formats = named(&["gemini-array", "ndjson"]);
    let refused = clash("geminiArray", &formats, &[locked("lines", &["ndjson"])]).unwrap_err();
    assert_eq!(
        refused,
        "its format `ndjson` is added by the plugin `lines` already: rename the format, or `vc plugin remove lines` first"
    );
    assert_eq!(clash("geminiArray", &formats, &[locked("geminiArray", &["gemini-array"])]), Ok(()));
    assert_eq!(clash("geminiArray", &formats, &[locked("lines", &["jsonl"])]), Ok(()));
}
