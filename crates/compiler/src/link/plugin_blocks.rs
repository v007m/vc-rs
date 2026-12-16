//! The block an api of a type a plugin adds sends, against what its plugin takes: a
//! `${secret.X}` that `vibranium.lock` does not grant the plugin is V2327 (D1164), and a block
//! that breaks the type's JSON Schema is V2326 (D1165). Only a ready plugin's schema is held: a
//! templated value is left out, as is all that is under it, since a run renders it.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use serde_json::Value;
use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Namespace, Protocol, Reference, Segment, SourceSpan, TemplateValue};
use vc_parser::Node;
use vc_template::{SchemaValidator, compile_schema};

use super::build;
use super::project::{self, Project, Source};
use crate::{PluginTypeInput, PluginTypes, TypeState};

/// The compiled schema of each type a ready plugin adds.
pub struct Schemas(BTreeMap<String, SchemaValidator>);

impl Schemas {
    /// The schemas of the ready types of `types`; one that does not compile is left out, as
    /// `vc plugin add` refuses it.
    pub fn of(types: &PluginTypes) -> Self {
        let ready = types.iter().filter(|(_, added)| added.state == TypeState::Ready);
        let compiled = ready.filter_map(|(name, added)| {
            let schemas = IndexMap::from([(name.clone(), added.schema.clone()?)]);
            Some((name.clone(), compile_schema(&schemas, name).ok()?))
        });
        Self(compiled.collect())
    }
}

/// One api of an added type: its file, its node, its type's name and the block it sends.
struct Sent<'s, 'n> {
    source: &'s Source<'n>,
    api: &'n Node,
    name: &'n str,
    block: TemplateValue,
}

/// V2327 and V2326 for each api of an added type in `source`, once per place.
pub fn check(project: &Project<'_>, source: &Source<'_>, schemas: &Schemas) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = Vec::new();
    for api in project::list(source.root, "apis") {
        if project.protocol(source.root, api) != Protocol::Plugin {
            continue;
        }
        let Some((name, block)) = build::plugin_block(source, api) else { continue };
        let Some(added) = project.plugin_types.get(name) else { continue };
        let sent = Sent { source, api, name, block };
        let mut own = ungranted(&sent, added);
        own.extend(schemas.0.get(name).map(|schema| breaks(&sent, (added, schema))).unwrap_or_default());
        let fresh: Vec<Diagnostic> = own.into_iter().filter(|new| !found.iter().any(|old| same(old, new))).collect();
        found.extend(fresh);
    }
    found
}

/// Whether two diagnostics say the same at the same place, as one in a file's block does for
/// each api that sends it.
fn same(old: &Diagnostic, new: &Diagnostic) -> bool {
    old.code == new.code && old.primary.span == new.primary.span && old.message == new.message
}

/// V2327 at each `${secret.X}` in the block that the lock does not grant the plugin.
fn ungranted(sent: &Sent<'_, '_>, added: &PluginTypeInput) -> Vec<Diagnostic> {
    let secret = |reference: &&Reference| reference.ns == Namespace::Secret;
    let named = sent.block.references().into_iter().filter(secret).filter_map(|reference| {
        match reference.path.segments.first() {
            Some(Segment::Key(name)) => Some((reference, name.as_str())),
            _ => None,
        }
    });
    let plugin = added.plugin.as_str();
    let refused = named.filter(|(_, name)| !added.secrets.iter().any(|granted| granted == name));
    refused.map(|(reference, name)| not_granted(reference.span, (name, plugin))).collect()
}

/// V2327 at `span`, a `${secret.name}` the plugin is not granted.
fn not_granted(span: SourceSpan, (name, plugin): (&str, &str)) -> Diagnostic {
    let message = format!("`${{secret.{name}}}` is not granted to plugin `{plugin}`, so the plugin cannot be sent it");
    Diagnostic::new(Code::V2327, span, message).label("not granted in vibranium.lock").help(format!(
        "list `{name}` under `permissions.secrets` in the plugin's manifest and `vc plugin add` it again, or leave the secret out"
    ))
}

/// V2326 for each way the block breaks the type's schema, but at a templated value or under one.
fn breaks(sent: &Sent<'_, '_>, (added, schema): (&PluginTypeInput, &SchemaValidator)) -> Vec<Diagnostic> {
    let mut templated = Vec::new();
    let body = json(&sent.block, "", &mut templated);
    let rendered =
        |at: &str| templated.iter().any(|place: &String| at == place || at.starts_with(&format!("{place}/")));
    let faults = schema.faults(&body).into_iter().filter(|(at, _)| !rendered(at));
    faults.map(|(at, reason)| broken(sent, (&added.plugin, &at, &reason))).collect()
}

/// V2326 at the value the pointer `at` names in the api's block or its file's, else at the
/// api's block key.
fn broken(sent: &Sent<'_, '_>, (plugin, at, reason): (&str, &str, &str)) -> Diagnostic {
    let name = sent.name;
    let blocks = [sent.api.get(name), sent.source.root.get(name)];
    let value = blocks.into_iter().flatten().find_map(|block| located(block, at).filter(|_| !at.is_empty()));
    let key = ["type", "id"].into_iter().find_map(|key| sent.api.entry(key));
    let span = value.map(|node| node.span).or_else(|| sent.api.entry(name).or(key).map(|entry| entry.key_span));
    let place = if at.is_empty() { String::new() } else { format!(" at `{at}`") };
    let message = format!("the `{name}` block does not fit plugin `{plugin}`'s schema{place}: {reason}");
    Diagnostic::new(Code::V2326, span.unwrap_or(sent.api.span), message)
        .label("does not fit the schema")
        .help(format!("write the block as the `{name}` schema in plugin `{plugin}`'s manifest asks"))
}

/// The node the JSON pointer `at` names under `block`, when it is written there.
fn located<'n>(block: &'n Node, at: &str) -> Option<&'n Node> {
    at.split('/').skip(1).try_fold(block, |node, segment| {
        let segment = segment.replace("~1", "/").replace("~0", "~");
        node.get(&segment).or_else(|| segment.parse().ok().and_then(|index: usize| node.items().get(index)))
    })
}

/// `value` as JSON, with each templated value as `null` and its pointer added to `templated`.
fn json(value: &TemplateValue, at: &str, templated: &mut Vec<String>) -> Value {
    let under = |key: &str| format!("{at}/{}", key.replace('~', "~0").replace('/', "~1"));
    match value {
        TemplateValue::Null => Value::Null,
        TemplateValue::Bool(flag) => Value::Bool(*flag),
        TemplateValue::Number(number) => Value::Number(number.clone()),
        TemplateValue::String(text) => text.as_literal().map_or_else(
            || {
                templated.push(at.to_owned());
                Value::Null
            },
            |text| Value::String(text.to_owned()),
        ),
        TemplateValue::List(items) => Value::Array(
            items.iter().enumerate().map(|(index, item)| json(item, &under(&index.to_string()), templated)).collect(),
        ),
        TemplateValue::Map(map) => {
            Value::Object(map.iter().map(|(key, item)| (key.clone(), json(item, &under(key), templated))).collect())
        }
        TemplateValue::Cel(_) | TemplateValue::Extend { .. } => {
            templated.push(at.to_owned());
            Value::Null
        }
    }
}

#[cfg(test)]
#[path = "plugin_blocks_tests.rs"]
mod tests;
