//! A manifest's `formats` (D1427): the response formats a format plugin adds, each a name an
//! api's `ai.format` writes.
//!
//! ```yaml
//! formats:
//!   - name: gemini-array
//! ```
//!
//! A name is a lowercase word with dashes that is no built-in format and not `plugin`; it may be
//! the plugin's own ID (D1428). Another plugin's format of the same name is refused when the
//! plugin is added ([`clash`]). This vc reads whole bodies only: `streams: true` and
//! `converses: true` are refused (D1440), and a format takes no `schema` of its own.

use serde_json::Value as Json;
use vc_interfaces::{PluginFormat, PluginKind};
use vc_model::AiFormatName;
use vc_parser::{Node, Value};

use crate::plugin_lock::Locked;
use crate::plugin_manifest_types::clash_in;

/// The name an api's plugin facet keeps (D1428).
const RESERVED: &str = "plugin";

/// The keys a later vc may read, refused when `true` (D1440).
const RESERVED_FLAGS: [&str; 2] = ["streams", "converses"];

/// The `formats` of a manifest of `kind`.
///
/// # Errors
///
/// What is wrong: `formats` on a plugin that is not a format plugin, none on one that is, or a
/// format that is listed twice, whose name is wrong, or that asks for what this vc does not do.
pub fn formats(node: Option<&Node>, kind: PluginKind) -> Result<Vec<PluginFormat>, String> {
    if kind != PluginKind::Format {
        return node.map_or(Ok(Vec::new()), |_| Err(not_a_format(kind)));
    }
    let list = node.ok_or_else(|| "a format plugin lists no `formats`".to_owned())?;
    if !matches!(list.value, Value::Seq(_)) {
        return Err(format!("`formats` is {}, not a list", list.kind_name()));
    }
    let mut read: Vec<PluginFormat> = Vec::new();
    for item in list.items() {
        let format = one(item)?;
        if read.iter().any(|known| known.name == format.name) {
            return Err(format!("it lists the format `{}` twice", format.name));
        }
        read.push(format);
    }
    if read.is_empty() { Err("a format plugin lists no `formats`".to_owned()) } else { Ok(read) }
}

fn not_a_format(kind: PluginKind) -> String {
    let kind = vc_compiler::article(kind.name());
    format!("it is {kind} plugin and lists `formats`; only a format plugin adds formats")
}

/// One `{name, streams?, converses?}` item.
fn one(item: &Node) -> Result<PluginFormat, String> {
    let name = item.get("name").and_then(Node::as_str).ok_or_else(|| "a `formats` item has no `name`".to_owned())?;
    taken(name)?;
    for key in RESERVED_FLAGS {
        reserved(item, (name, key))?;
    }
    if item.get("schema").is_some() {
        return Err(format!(
            "its format `{name}` has `schema`; a format takes no keys of its own: add a format per variant, or read settings from `plugins[].config`"
        ));
    }
    Ok(PluginFormat { name: name.to_owned() })
}

/// Refuses `key: true` on the format `name`, and anything but a bool.
fn reserved(item: &Node, (name, key): (&str, &str)) -> Result<(), String> {
    let Some(node) = item.get(key) else { return Ok(()) };
    match vc_compiler::to_json(node) {
        Json::Bool(false) => Ok(()),
        Json::Bool(true) => {
            Err(format!("its format `{name}` has `{key}: true`; this vc reads plugin formats from whole bodies only"))
        }
        _ => {
            let written = node.as_scalar().map_or_else(|| node.kind_name().to_owned(), |scalar| scalar.text.clone());
            Err(format!("its format `{name}` has `{key}: {written}`, not true or false"))
        }
    }
}

/// Why `name` cannot name a plugin format, if it cannot.
fn taken(name: &str) -> Result<(), String> {
    if !vc_compiler::is_lower_word(name, true) {
        let suggested = vc_compiler::tag(name);
        return Err(format!("its format `{name}` is not a lowercase word with dashes, such as `{suggested}`"));
    }
    if AiFormatName::from_key(name).is_some() {
        return Err(format!("its format `{name}` is a built-in format"));
    }
    if name == RESERVED {
        return Err(format!("its format `{name}` is a name vc keeps for plugin formats"));
    }
    Ok(())
}

/// Why the plugin `id` with `formats` cannot be added beside the `locked` plugins: another of
/// them adds a format of the same name.
///
/// # Errors
///
/// The first clash, with how to resolve it.
pub fn clash(id: &str, formats: &[PluginFormat], locked: &[Locked]) -> Result<(), String> {
    let names: Vec<&str> = formats.iter().map(|format| format.name.as_str()).collect();
    clash_in((id, "format", &names), locked, |other| &other.formats)
}

#[cfg(test)]
#[path = "plugin_manifest_formats_tests.rs"]
mod tests;
