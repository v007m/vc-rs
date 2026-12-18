//! `vibranium.lock`: each approved plugin, where it came from, what that resolved to, its
//! integrity, the api types (D1165), scorers (D1397) and formats (D1429) it adds, and the
//! permissions approved for it. `vc plugin add` and `vc plugin remove` write it; a run refuses a plugin whose manifest asks
//! for more than it grants.

use std::fmt::Write as _;

use vc_interfaces::PluginPermissions;
use vc_parser::{Node, write_text};

use crate::plugin_manifest::{permissions, required, texts, yaml};

/// The lock format this engine reads and writes.
const LOCK_VERSION: &str = "1";

/// The head of every lock file.
const HEADER: &str = "\
# The plugins `vc plugin add` approved, with what each may reach. Written by vc; commit it and
# review changes to it like code. A run refuses a plugin that asks for more than this grants.
";

/// One approved plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked {
    pub id: String,
    pub source: String,
    pub resolved: String,
    pub integrity: String,
    /// The api types it adds, so `vc check` knows them on a clone where it is not installed;
    /// written only when it adds some, and read as none from a lock written before (D1165).
    pub types: Vec<String>,
    /// The scorers it adds, for the same reason; written only when it adds some (D1397).
    pub scorers: Vec<String>,
    /// The response formats it adds, for the same reason; written only when it adds some (D1429).
    pub formats: Vec<String>,
    pub permissions: PluginPermissions,
}

/// The plugins in a lock file's `text`.
///
/// # Errors
///
/// What is wrong with it: not YAML, another lock version, or a plugin missing a field.
pub fn read(text: &str) -> Result<Vec<Locked>, String> {
    let root = yaml(text)?;
    let version = required(&root, "lockVersion")?;
    if version != LOCK_VERSION {
        return Err(format!("it is lock version {version}; this vc reads version {LOCK_VERSION}"));
    }
    root.get("plugins").map(Node::items).unwrap_or_default().iter().map(locked).collect()
}

fn locked(item: &Node) -> Result<Locked, String> {
    let id = required(item, "id")?;
    let named = |reason: String| format!("plugin `{id}`: {reason}");
    Ok(Locked {
        source: required(item, "source").map_err(named)?,
        resolved: required(item, "resolved").map_err(named)?,
        integrity: required(item, "integrity").map_err(named)?,
        types: texts(Some(item), "types").map_err(named)?,
        scorers: texts(Some(item), "scorers").map_err(named)?,
        formats: texts(Some(item), "formats").map_err(named)?,
        permissions: permissions(item.get("permissions")).map_err(named)?,
        id,
    })
}

/// `plugins` with `plugin` in place of the one with its ID, in ID order.
pub fn with(mut plugins: Vec<Locked>, plugin: Locked) -> Vec<Locked> {
    plugins.retain(|old| old.id != plugin.id);
    plugins.push(plugin);
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    plugins
}

/// The lock file for `plugins`.
pub fn render(plugins: &[Locked]) -> String {
    let mut out = format!("{HEADER}lockVersion: {LOCK_VERSION}\n");
    if plugins.is_empty() {
        out.push_str("plugins: []\n");
        return out;
    }
    out.push_str("plugins:\n");
    for plugin in plugins {
        let _ = writeln!(out, "  - id: {}", write_text(&plugin.id, false));
        for (key, value) in
            [("source", &plugin.source), ("resolved", &plugin.resolved), ("integrity", &plugin.integrity)]
        {
            let _ = writeln!(out, "    {key}: {}", write_text(value, false));
        }
        for (key, names) in [("types", &plugin.types), ("scorers", &plugin.scorers), ("formats", &plugin.formats)] {
            if !names.is_empty() {
                let _ = writeln!(out, "    {key}: [{}]", listed(names));
            }
        }
        out.push_str("    permissions:\n");
        let granted = &plugin.permissions;
        for (key, values) in [("hosts", &granted.network), ("secrets", &granted.secrets), ("files", &granted.files)] {
            let _ = writeln!(out, "      {key}: [{}]", listed(values));
        }
        if !granted.redacted {
            out.push_str("      redacted: false\n");
        }
    }
    out
}

/// `values` written as the items of a flow list: `a, "b c"`.
fn listed(values: &[String]) -> String {
    values.iter().map(|value| write_text(value, true)).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use vc_interfaces::PluginPermissions;

    use super::{Locked, read, render, with};

    fn plugin(id: &str, secrets: &[&str]) -> Locked {
        Locked {
            id: id.to_owned(),
            source: format!("npm:@acme/{id}@^2"),
            resolved: format!("@acme/{id}@2.1.0"),
            integrity: "sha512-abc==".to_owned(),
            types: Vec::new(),
            scorers: Vec::new(),
            formats: Vec::new(),
            permissions: PluginPermissions {
                network: vec!["api.acme.dev".to_owned()],
                secrets: secrets.iter().map(|&secret| secret.to_owned()).collect(),
                ..PluginPermissions::default()
            },
        }
    }

    #[test]
    fn a_lock_is_written_in_id_order_and_read_back() {
        let plugins = with(with(Vec::new(), plugin("report", &["reportToken"])), plugin("acmeAuth", &[]));
        let text = render(&plugins);
        assert!(text.starts_with("# The plugins `vc plugin add` approved"), "{text}");
        let body = concat!(
            "lockVersion: 1\nplugins:\n",
            "  - id: acmeAuth\n    source: npm:@acme/acmeAuth@^2\n    resolved: \"@acme/acmeAuth@2.1.0\"\n",
            "    integrity: sha512-abc==\n    permissions:\n",
            "      hosts: [api.acme.dev]\n      secrets: []\n      files: []\n",
            "  - id: report\n    source: npm:@acme/report@^2\n    resolved: \"@acme/report@2.1.0\"\n",
            "    integrity: sha512-abc==\n    permissions:\n",
            "      hosts: [api.acme.dev]\n      secrets: [reportToken]\n      files: []\n",
        );
        assert!(text.ends_with(body), "{text}");
        assert_eq!(read(&text).unwrap(), plugins);
        let replaced = with(plugins, plugin("report", &[]));
        assert_eq!(replaced.len(), 2);
        assert_eq!(replaced[1].permissions.secrets, Vec::<String>::new());
    }

    #[test]
    fn an_executor_s_types_are_written_and_read_back_and_an_older_entry_has_none() {
        let kv = Locked { types: vec!["kv".to_owned(), "kvadmin".to_owned()], ..plugin("kv", &[]) };
        let text = render(std::slice::from_ref(&kv));
        assert!(text.contains("    integrity: sha512-abc==\n    types: [kv, kvadmin]\n    permissions:\n"), "{text}");
        assert!(text.contains("lockVersion: 1\n"), "the version stays 1: {text}");
        assert_eq!(read(&text).unwrap(), [kv]);
        let older = render(&[plugin("report", &[])]);
        assert!(!older.contains("types:"), "{older}");
        assert_eq!(read(&older).unwrap()[0].types, Vec::<String>::new());
    }

    #[test]
    fn a_scorer_plugin_s_scorers_and_redacted_false_are_written_and_read_back_and_an_older_entry_has_neither() {
        let permissions = PluginPermissions { redacted: false, ..PluginPermissions::default() };
        let guard =
            Locked { scorers: vec!["toxicity".to_owned(), "pii".to_owned()], permissions, ..plugin("guard", &[]) };
        let text = render(std::slice::from_ref(&guard));
        assert!(
            text.contains("    integrity: sha512-abc==\n    scorers: [toxicity, pii]\n    permissions:\n"),
            "{text}"
        );
        assert!(text.ends_with("      files: []\n      redacted: false\n"), "{text}");
        assert!(text.contains("lockVersion: 1\n"), "the version stays 1: {text}");
        assert_eq!(read(&text).unwrap(), [guard]);
        let older = render(&[plugin("report", &[])]);
        assert!(!older.contains("scorers:") && !older.contains("redacted"), "{older}");
        let read_back = &read(&older).unwrap()[0];
        assert_eq!((read_back.scorers.as_slice(), read_back.permissions.redacted), (&[][..], true));
    }

    #[test]
    fn a_format_plugin_s_formats_and_redacted_false_are_written_and_read_back_and_an_older_entry_has_none() {
        let permissions = PluginPermissions { redacted: false, ..PluginPermissions::default() };
        let reader = Locked { formats: vec!["gemini-array".to_owned()], permissions, ..plugin("geminiArray", &[]) };
        let text = render(std::slice::from_ref(&reader));
        assert!(
            text.contains("    integrity: sha512-abc==\n    formats: [gemini-array]\n    permissions:\n"),
            "{text}"
        );
        assert!(text.ends_with("      files: []\n      redacted: false\n"), "{text}");
        assert!(text.contains("lockVersion: 1\n"), "the version stays 1: {text}");
        assert_eq!(read(&text).unwrap(), std::slice::from_ref(&reader));
        let older = render(&[plugin("report", &[])]);
        assert!(!older.contains("formats:"), "{older}");
        assert_eq!(read(&older).unwrap()[0].formats, Vec::<String>::new());
        let granted = reader.permissions;
        assert_eq!(PluginPermissions { redacted: false, ..granted.clone() }.beyond(&granted), Vec::<String>::new());
        let narrower = PluginPermissions::default();
        assert_eq!(granted.beyond(&narrower), [vc_interfaces::NOT_REDACTED], "beyond() is unchanged");
    }

    #[test]
    fn an_empty_lock_keeps_its_list_and_a_wrong_one_says_why() {
        assert_eq!(read(&render(&[])).unwrap(), []);
        assert!(render(&[]).ends_with("lockVersion: 1\nplugins: []\n"));
        assert_eq!(read("lockVersion: 2\nplugins: []\n").unwrap_err(), "it is lock version 2; this vc reads version 1");
        assert_eq!(read("lockVersion: 1\nplugins:\n  - id: a\n").unwrap_err(), "plugin `a`: it has no `source`");
    }
}
