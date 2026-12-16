//! A manifest's `types` (D1165): the api types an executor plugin adds, each a name and the inline
//! JSON Schema its block must fit.
//!
//! ```yaml
//! types:
//!   - name: kv
//!     schema: {type: object, required: [op, key], properties: {op: {enum: [get, put]}}}
//! ```
//!
//! A name is a lowercase word that is no built-in api type and no key an api file or api item
//! takes; it may be the plugin's own ID. A schema must compile. Another plugin's type of the same
//! name is refused when the plugin is added ([`clash`]).

use indexmap::IndexMap;
use vc_interfaces::{PluginKind, PluginType};
use vc_model::{FileKind, Protocol};
use vc_parser::{Node, Value};

use crate::plugin_lock::Locked;

/// The `types` of a manifest of `kind`; none when it lists none.
///
/// # Errors
///
/// What is wrong: `types` on a plugin that is not an executor, a name that is not a lowercase
/// word, is listed twice, or is a built-in type or an api key, or a schema that does not compile.
pub fn types(node: Option<&Node>, kind: PluginKind) -> Result<Vec<PluginType>, String> {
    let Some(list) = node else { return Ok(Vec::new()) };
    if kind != PluginKind::Executor {
        let kind = vc_compiler::article(kind.name());
        return Err(format!("it is {kind} plugin and lists `types`; only an executor plugin adds api types"));
    }
    if !matches!(list.value, Value::Seq(_)) {
        return Err(format!("`types` is {}, not a list", list.kind_name()));
    }
    let mut read: Vec<PluginType> = Vec::new();
    for item in list.items() {
        let plugin_type = one(item)?;
        if read.iter().any(|known| known.name == plugin_type.name) {
            return Err(format!("it lists the type `{}` twice", plugin_type.name));
        }
        read.push(plugin_type);
    }
    Ok(read)
}

/// One `{name, schema}` item.
fn one(item: &Node) -> Result<PluginType, String> {
    let name = item.get("name").and_then(Node::as_str).ok_or_else(|| "a `types` item has no `name`".to_owned())?;
    taken(name)?;
    let schema = item.get("schema").ok_or_else(|| format!("its type `{name}` has no `schema`"))?;
    let schema = vc_compiler::to_json(schema);
    let compiled = vc_template::compile_schema(&IndexMap::from([(name.to_owned(), schema.clone())]), name);
    if let Err(error) = compiled {
        return Err(format!("the schema of its type `{name}` does not compile: {}", invalid(&error)));
    }
    Ok(PluginType { name: name.to_owned(), schema })
}

/// The validator's reason a schema does not compile, at the pointer where it breaks.
fn invalid(error: &vc_template::SchemaError) -> String {
    match error {
        vc_template::SchemaError::Invalid { at, reason, .. } if !at.is_empty() => format!("{reason} (at `{at}`)"),
        vc_template::SchemaError::Invalid { reason, .. } => reason.clone(),
        other => other.to_string(),
    }
}

/// Why `name` cannot name a plugin type, if it cannot.
fn taken(name: &str) -> Result<(), String> {
    if !vc_compiler::is_lower_word(name, false) {
        let word: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
        return Err(format!("its type `{name}` is not a lowercase word, such as `{}`", word.to_ascii_lowercase()));
    }
    if Protocol::ALL.iter().any(|protocol| protocol.key() == name) {
        return Err(format!("its type `{name}` is a built-in api type"));
    }
    let file = vc_compiler::keys_at(FileKind::Api, &[]);
    let item = vc_compiler::keys_at(FileKind::Api, &["apis", "-"]);
    if file.iter().chain(&item).any(|key| key.name == name) {
        return Err(format!("its type `{name}` is a key an api file takes, so its block could not be told apart"));
    }
    Ok(())
}

/// Why the plugin `id` with `types` cannot be added beside the `locked` plugins: another of
/// them adds a type of the same name.
///
/// # Errors
///
/// The first clash, with how to resolve it.
pub fn clash(id: &str, types: &[PluginType], locked: &[Locked]) -> Result<(), String> {
    for other in locked.iter().filter(|other| other.id != id) {
        if let Some(name) = types.iter().map(|plugin_type| &plugin_type.name).find(|name| other.types.contains(name)) {
            return Err(format!(
                "its type `{name}` is added by the plugin `{}` already: rename the type, or `vc plugin remove {}` first",
                other.id, other.id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "plugin_manifest_types_tests.rs"]
mod tests;
