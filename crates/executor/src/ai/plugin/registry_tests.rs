use std::sync::Arc;

use vc_interfaces::{PluginFormat, PluginKind, PluginManifest, PluginPermissions, Secrets};
use vc_testkit::FakePlugin;

use super::{FormatPlugin, PluginFormats};

fn reader(id: &str) -> FormatPlugin {
    let manifest = PluginManifest {
        id: id.to_owned(),
        version: "1.0.0".to_owned(),
        kind: PluginKind::Format,
        command: "python3".to_owned(),
        args: Vec::new(),
        permissions: PluginPermissions::default(),
        types: Vec::new(),
        scorers: Vec::new(),
        formats: vec![PluginFormat { name: "gemini-array".to_owned() }],
    };
    FormatPlugin::new(Arc::new(FakePlugin::new(manifest, &Secrets::new())), "blake3-a".to_owned())
}

#[test]
fn a_format_is_found_by_name_and_plugin_and_redacted_unless_granted_otherwise() {
    let formats =
        PluginFormats::new().with("gemini-array", reader("geminiArray")).with("raw", reader("open").redacted(false));
    let found = formats.get(("gemini-array", "geminiArray")).unwrap();
    assert_eq!((found.integrity(), found.is_redacted()), ("blake3-a", true));
    assert!(!formats.get(("raw", "open")).unwrap().is_redacted());
    let debug = format!("{formats:?}");
    assert!(debug.contains("geminiArray") && debug.contains("redacted"), "{debug}");
}

#[test]
fn an_unusable_or_missing_format_says_why_with_v5118() {
    let formats = PluginFormats::new().unusable("gemini-array", ("geminiArray", "not listed in `plugins:`"));
    let refused = formats.get(("gemini-array", "geminiArray")).unwrap_err();
    assert_eq!(refused.code.as_deref(), Some("V5118"));
    assert_eq!(refused.message, "plugin `geminiArray` could not start: not listed in `plugins:`");
    let missing = formats.get(("other", "geminiArray")).unwrap_err();
    assert_eq!(
        missing.message,
        "plugin `geminiArray` could not start: the run has no plugin `geminiArray` reading the format `other`"
    );
    let usable = formats.with("gemini-array", reader("geminiArray"));
    assert!(usable.get(("gemini-array", "geminiArray")).is_ok(), "a usable plugin replaces the reason");
}
