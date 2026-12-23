//! A plugin's `vibranium.plugin.yaml`: its ID, version and type, the program that starts it,
//! and what it may reach.
//!
//! ```yaml
//! id: htmlReport
//! version: 1.2.0
//! type: reporter
//! entry: {command: python3, args: [report.py]}
//! permissions: {hosts: [], secrets: [reportToken], files: [.vibranium/reports]}
//! ```
//!
//! An executor plugin also lists the api types it adds (`types`, [`crate::plugin_manifest_types`]),
//! a scorer plugin the scorers it adds (`scorers`, [`crate::plugin_manifest_scorers`]) and a
//! format plugin the response formats it adds (`formats`, [`crate::plugin_manifest_formats`]);
//! only a scorer or format plugin may ask for inputs that skip `redact.rules`
//! (`permissions.redacted: false`, D1401, D1434). Keys this vc does not know are left alone.

use vc_interfaces::{PluginKind, PluginManifest, PluginPermissions};
use vc_model::SourceFileId;
use vc_parser::{Node, Syntax, Value};

/// `text` read as a manifest.
///
/// # Errors
///
/// What is wrong with it, for a refusal: not YAML, a field missing, an ID that is not
/// camelCase, a type no host runs or wrong `types`; or an old key name (D880, D885), with the new one.
pub fn manifest(text: &str) -> Result<PluginManifest, String> {
    let root = yaml(text)?;
    renamed(&root)?;
    let id = required(&root, "id")?;
    if !vc_compiler::is_camel_id(&id) {
        return Err(format!("its id `{id}` is not a camelCase word, such as `{}`", vc_compiler::camel_id(&id)));
    }
    let version = required(&root, "version")?;
    let kind = required(&root, "type")?;
    let kind = PluginKind::named(&kind).ok_or_else(|| {
        let kinds = PluginKind::ALL.map(|kind| format!("`{}`", kind.name())).join(", ");
        format!("its type `{kind}` is not one of {kinds}")
    })?;
    let entry = root.get("entry").ok_or_else(|| "it has no `entry`".to_owned())?;
    let command = required(entry, "command").map_err(|_| "it has no `entry.command`".to_owned())?;
    let args = texts(Some(entry), "args")?;
    let permissions = permissions(root.get("permissions"))?;
    unredacted(&permissions, kind)?;
    let types = crate::plugin_manifest_types::types(root.get("types"), kind)?;
    let scorers = crate::plugin_manifest_scorers::scorers(root.get("scorers"), kind)?;
    let formats = crate::plugin_manifest_formats::formats(root.get("formats"), kind)?;
    Ok(PluginManifest { id, version, kind, command, args, permissions, types, scorers, formats })
}

/// Refuses `permissions.redacted: false` on a plugin whose inputs vc does not mask: only a
/// scorer (D1401) or format (D1434) plugin's inputs skip `redact.rules`.
fn unredacted(permissions: &PluginPermissions, kind: PluginKind) -> Result<(), String> {
    if permissions.redacted || matches!(kind, PluginKind::Scorer | PluginKind::Format) {
        return Ok(());
    }
    let kind = vc_compiler::article(kind.name());
    Err(format!(
        "it is {kind} plugin and sets `permissions.redacted: false`; only a scorer or format plugin's inputs skip redact.rules"
    ))
}

/// Refuses `kind` and `permissions.network`, the old names of `type` and `permissions.hosts`.
fn renamed(root: &Node) -> Result<(), String> {
    if root.get("kind").is_some() {
        return Err("it has `kind`, which is now `type`: rename the key".to_owned());
    }
    if root.get("permissions").is_some_and(|permissions| permissions.get("network").is_some()) {
        return Err("it has `permissions.network`, which is now `permissions.hosts`: rename the key".to_owned());
    }
    Ok(())
}

/// `text` parsed as YAML.
///
/// # Errors
///
/// When it is not YAML.
pub fn yaml(text: &str) -> Result<Node, String> {
    let (root, diagnostics) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, text);
    root.filter(|_| !diagnostics.has_errors()).ok_or_else(|| "it is not valid YAML".to_owned())
}

/// The scalar under `key` as text: `version: 1` reads as `1`.
///
/// # Errors
///
/// When it is missing, empty or not a scalar.
pub fn required(node: &Node, key: &str) -> Result<String, String> {
    let text = node.get(key).and_then(Node::as_scalar).map(|scalar| scalar.text.trim().to_owned());
    text.filter(|text| !text.is_empty()).ok_or_else(|| format!("it has no `{key}`"))
}

/// The `hosts`, `secrets` and `files` lists under `node`, each empty when left out, and
/// `redacted`, `true` when left out (D1401).
///
/// # Errors
///
/// When a list is not a list of text, or `redacted` is not `true` or `false`.
pub fn permissions(node: Option<&Node>) -> Result<PluginPermissions, String> {
    Ok(PluginPermissions {
        network: hosts(node)?,
        secrets: texts(node, "secrets")?,
        files: texts(node, "files")?,
        redacted: redacted(node)?,
    })
}

/// `redacted` under `node`; `true` when left out.
fn redacted(node: Option<&Node>) -> Result<bool, String> {
    let Some(written) = node.and_then(|node| node.get("redacted")) else { return Ok(true) };
    match vc_compiler::to_json(written) {
        serde_json::Value::Bool(redacted) => Ok(redacted),
        _ => Err(format!("`redacted` is {}, not true or false", written.kind_name())),
    }
}

/// `hosts`; a lock written before D885 holds the same list as `network`.
fn hosts(node: Option<&Node>) -> Result<Vec<String>, String> {
    let hosts = texts(node, "hosts")?;
    if hosts.is_empty() { texts(node, "network") } else { Ok(hosts) }
}

/// The list of scalars under `key`; empty when it is left out.
///
/// # Errors
///
/// When it is not a list of scalars.
pub fn texts(node: Option<&Node>, key: &str) -> Result<Vec<String>, String> {
    let Some(list) = node.and_then(|node| node.get(key)) else { return Ok(Vec::new()) };
    if !matches!(list.value, Value::Seq(_)) {
        return Err(format!("`{key}` is {}, not a list", list.kind_name()));
    }
    let text = |item: &Node| item.as_scalar().map(|scalar| scalar.text.clone());
    list.items().iter().map(|item| text(item).ok_or_else(|| format!("`{key}` holds {}", item.kind_name()))).collect()
}

#[cfg(test)]
mod tests {
    use vc_interfaces::{PluginKind, PluginPermissions};

    use super::manifest;

    #[test]
    fn reads_a_manifest_with_its_permissions() {
        let text = concat!(
            "id: htmlReport\nversion: 1\ntype: reporter\n",
            "entry: {command: python3, args: [report.py, --quiet]}\n",
            "permissions:\n  secrets: [reportToken]\n  files: [.vibranium/reports]\n",
        );
        let read = manifest(text).unwrap();
        assert_eq!((read.id.as_str(), read.version.as_str(), read.kind), ("htmlReport", "1", PluginKind::Reporter));
        assert_eq!(read.command, "python3");
        assert_eq!(read.args, ["report.py", "--quiet"]);
        let expected = PluginPermissions {
            network: Vec::new(),
            secrets: vec!["reportToken".to_owned()],
            files: vec![".vibranium/reports".to_owned()],
            redacted: true,
        };
        assert_eq!(read.permissions, expected);
    }

    #[test]
    fn says_what_is_wrong() {
        let base = "version: 1\ntype: reporter\nentry: {command: x}\n";
        let wrong = |text: &str| manifest(text).unwrap_err();
        assert_eq!(wrong(base), "it has no `id`");
        assert_eq!(
            wrong(&format!("id: html-report\n{base}")),
            "its id `html-report` is not a camelCase word, such as `htmlReport`"
        );
        assert_eq!(
            wrong("id: a\nversion: 1\ntype: pager\n"),
            "its type `pager` is not one of `reporter`, `auth`, `importer`, `executor`, `scorer`, `format`"
        );
        assert_eq!(wrong("id: a\nversion: 1\ntype: auth\nentry: {}\n"), "it has no `entry.command`");
        assert_eq!(
            wrong(&format!("id: a\n{base}permissions: {{secrets: apiKey}}\n")),
            "`secrets` is a value, not a list"
        );
        assert_eq!(wrong("id: [\n"), "it is not valid YAML");
    }

    #[test]
    fn the_old_key_names_are_refused_with_the_new_ones() {
        let old = "id: a\nversion: 1\nkind: reporter\nentry: {command: x}\n";
        assert_eq!(manifest(old).unwrap_err(), "it has `kind`, which is now `type`: rename the key");
        let network = "id: a\nversion: 1\ntype: auth\nentry: {command: x}\npermissions: {network: [api.acme.dev]}\n";
        let error = manifest(network).unwrap_err();
        assert_eq!(error, "it has `permissions.network`, which is now `permissions.hosts`: rename the key");
        let hosts = "id: a\nversion: 1\ntype: auth\nentry: {command: x}\npermissions: {hosts: [api.acme.dev]}\n";
        assert_eq!(manifest(hosts).unwrap().permissions.network, ["api.acme.dev"]);
    }
}
