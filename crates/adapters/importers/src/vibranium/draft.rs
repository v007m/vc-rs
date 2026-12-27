//! A parsed vc api file as a draft. The file's own keys move down onto each api the way the file
//! applies them, so an api keeps what it sent, and a file key no api can hold refuses the copy
//! (D1751). A value written out under a credential's name, at any depth of any key, becomes
//! `${secret.NAME}`, as do words too random to be anything but a secret (D1753), and every
//! `${secret.NAME}` the apis use is declared in the project.

use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use vc_interfaces::{DraftApi, DraftGroup, ImportDraft, ImportNote, ImportOptions, SecretFinding};
use vc_model::{Method, credential};

use crate::naming::camel;
use crate::secret::{Found, Secrets};
use crate::url::split_origin;

use super::carried::{carried, uncarried};

/// The keys a [`DraftApi`] has a field for; the others are copied as written.
const OWN: [&str; 8] = ["id", "name", "method", "path", "vars", "query", "body", "save"];

/// The draft of `doc`, an api file whose config sets `vars`.
pub fn draft(doc: &Value, vars: &Value, opts: &ImportOptions) -> Result<ImportDraft, String> {
    let apis = doc.get("apis").and_then(Value::as_array).ok_or("it has no `apis` list")?;
    refuse_uncarried(doc)?;
    let base = Base::of(doc.get("baseUrl").and_then(Value::as_str).unwrap_or_default(), vars, &opts.file_id);
    let mut found = Found::default();
    let mut drafted = Vec::new();
    for item in apis.iter().filter(|item| wanted(item, opts)) {
        let item = carried(doc, item);
        drafted.push(api(&item, &base.prefix, &mut Secrets { file: &opts.file_id, at: at(&item), found: &mut found }));
        used_secrets(&item, &mut found.secrets);
    }
    let group = DraftGroup {
        file_id: opts.file_id.clone(),
        name: doc.get("name").and_then(Value::as_str).map(str::to_owned),
        base_url: Some(base.url),
        config_vars: base.var.into_iter().collect(),
        apis: drafted,
        ..DraftGroup::default()
    };
    let notes = found.notes.into_iter().map(|message| ImportNote { at: opts.file_id.clone(), message });
    Ok(ImportDraft { groups: vec![group], secrets: found.secrets, notes: notes.collect(), ..ImportDraft::default() })
}

/// Where the apis go: the base URL to write, the var holding its origin when it renders to a
/// URL, and the path under the origin each api's path moves below.
struct Base {
    url: String,
    var: Option<(String, Value)>,
    prefix: String,
}

impl Base {
    fn of(written: &str, vars: &Value, file_id: &str) -> Self {
        let rendered = rendered(written, vars);
        let Some((origin, rest)) = split_origin(&rendered) else {
            return Self { url: written.to_owned(), var: None, prefix: String::new() };
        };
        let name = format!("{}Url", camel(file_id));
        let url = format!("${{var.{name}}}");
        let prefix = rest.trim_end_matches('/').to_owned();
        Self { url, var: Some((name, json!(origin))), prefix }
    }
}

/// `written` with a leading `${var.NAME}` replaced by the config's value for it.
fn rendered(written: &str, vars: &Value) -> String {
    let Some(rest) = written.strip_prefix("${var.") else { return written.to_owned() };
    let Some((name, tail)) = rest.split_once('}') else { return written.to_owned() };
    vars.get(name).and_then(Value::as_str).map_or_else(|| written.to_owned(), |value| format!("{value}{tail}"))
}

/// Whether `--operation` keeps `item`: every api when it names none, else those it names by ID
/// or full ID.
fn wanted(item: &Value, opts: &ImportOptions) -> bool {
    let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
    let full = format!("{}#{id}", opts.file_id);
    opts.only.is_empty() || opts.only.iter().any(|only| *only == id || *only == full)
}

/// Refuses a file with a key no api can carry, naming each, so a copy never drops one.
fn refuse_uncarried(doc: &Value) -> Result<(), String> {
    let keys = uncarried(doc);
    if keys.is_empty() {
        return Ok(());
    }
    let named: Vec<String> = keys.iter().map(|key| format!("`{key}`")).collect();
    let them = if keys.len() == 1 { "it" } else { "them" };
    Err(format!(
        "it sets {}, which no api can carry into another file: take {them} out of the collection, save, then \
         add {them} to the project by hand",
        named.join(", ")
    ))
}

fn at(item: &Map<String, Value>) -> String {
    let text = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let method = item.get("method").and_then(Value::as_str).unwrap_or("GET").to_ascii_uppercase();
    format!("{method} {}", text("path"))
}

fn api(item: &Map<String, Value>, prefix: &str, secrets: &mut Secrets<'_>) -> DraftApi {
    let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let method = text("method").and_then(|name| Method::named(&name.to_ascii_uppercase())).unwrap_or(Method::Get);
    let extra = item.iter().filter(|(key, _)| !OWN.contains(&key.as_str()));
    DraftApi {
        id: text("id").unwrap_or_default(),
        name: text("name"),
        method,
        path: format!("{prefix}{}", text("path").unwrap_or_default()),
        vars: fields("var", item.get("vars"), secrets),
        query: fields("query", item.get("query"), secrets)
            .into_iter()
            .map(|(name, value)| (name, scalar(&value)))
            .collect(),
        body: item.get("body").map(|body| deep("body", body.clone(), secrets)),
        save: object(item.get("save")).into_iter().map(|(name, value)| (name, scalar(&value))).collect(),
        extra: extra.map(|(key, value)| (key.clone(), scrubbed(key, value, secrets))).collect(),
        ..DraftApi::default()
    }
}

/// `value` of the key `key` with its secrets replaced: a credential header written out, and, at
/// any depth of any other key, a value written out under a credential's name and any word too
/// random to be anything but a secret.
fn scrubbed(key: &str, value: &Value, secrets: &mut Secrets<'_>) -> Value {
    if key != "headers" {
        return deep(key, value.clone(), secrets);
    }
    Value::Object(fields("header", Some(value), secrets).into_iter().collect())
}

/// The fields of the map `value`, each a `kind` (`header`, `query`, `var`) with its secrets
/// replaced: a value written out under a credential's name, and any word too random to be
/// anything but a secret, become `${secret.…}`.
fn fields(kind: &str, value: Option<&Value>, secrets: &mut Secrets<'_>) -> IndexMap<String, Value> {
    object(value).into_iter().map(|field| scrubbed_field(kind, field, secrets)).collect()
}

/// The field `name` of a `kind` with its secrets replaced: written out under a credential's
/// name it is a reference, and a map or list in it is scrubbed through.
fn scrubbed_field(kind: &str, (name, value): (String, Value), secrets: &mut Secrets<'_>) -> (String, Value) {
    let place = format!("{kind} {name}");
    let scrubbed = match value {
        Value::String(text) => json!(secrets.named(&place, &name, &text)),
        Value::Number(_) if credential(&name) => json!(secrets.reference(&place)),
        other => deep(&place, other, secrets),
    };
    (name, scrubbed)
}

/// `value`, found at `place` (`auth`, `var trace`), with its secrets replaced at any depth: each
/// field of a map as [`scrubbed_field`] does, named after the place's first word.
fn deep(place: &str, value: Value, secrets: &mut Secrets<'_>) -> Value {
    match value {
        Value::Object(map) => {
            let kind = place.split(' ').next().unwrap_or(place);
            Value::Object(map.into_iter().map(|field| scrubbed_field(kind, field, secrets)).collect())
        }
        Value::Array(items) => items.into_iter().map(|item| deep(place, item, secrets)).collect(),
        Value::String(text) => json!(secrets.text(place, &text)),
        other => other,
    }
}

/// Every `${secret.NAME}` `item` uses, as a secret the project must declare.
fn used_secrets(item: &Map<String, Value>, secrets: &mut Vec<SecretFinding>) {
    let text = Value::Object(item.clone()).to_string();
    for part in text.split("${secret.").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !name.is_empty() && !secrets.iter().any(|secret| secret.name == name) {
            secrets.push(SecretFinding { name, found_at: format!("{}: uses it", at(item)) });
        }
    }
}

fn object(value: Option<&Value>) -> IndexMap<String, Value> {
    value.and_then(Value::as_object).map(|map| map.clone().into_iter().collect()).unwrap_or_default()
}

fn scalar(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}
