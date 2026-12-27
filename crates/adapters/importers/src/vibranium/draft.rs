//! A parsed vc api file as a draft. The file's own keys move down onto each api the way the file
//! applies them, so an api keeps what it sent, and a file key no api can hold refuses the copy
//! (D1751) or, when it changes nothing sent, is left out with a note (D1757). A value written out
//! under a credential's name, at any depth of a key that sends it, becomes `${secret.NAME}`, as do
//! words too random to be anything but a secret (D1753); a check is copied as written (D1759).
//! Every `${secret.NAME}` the apis and the base URL use is declared in the project, and every
//! config var they read goes with them (D1758, D1784). With `--operation`, a file none of whose
//! apis it names is passed over whole: never refused, and none of its notes or secrets (D1791).
//! A `query` or `save` whose values are not all text is copied as written (D1794), and an api
//! of a type that takes no `path`, `method` or `query` gets none (D1795).

use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use vc_interfaces::{DraftApi, DraftGroup, ImportDraft, ImportNote, ImportOptions, SecretFinding};
use vc_model::{CONFIG_FILES, Method, Protocol, credential, template_reads};

use crate::naming::camel;
use crate::secret::{Found, Secrets};
use crate::url::split_origin;

use super::carried::{carried, dropped, refused};
use super::vars::config_reads;

/// The keys a [`DraftApi`] has a field for; the others are copied as written.
const OWN: [&str; 8] = ["id", "name", "method", "path", "vars", "query", "body", "save"];

/// The keys that check a response rather than send a request: a value there is what the api
/// expects back, never a credential it sends, so it is copied as written (D1759).
const CHECKS: [&str; 2] = ["expect", "saveOn"];

/// The draft of `doc`, an api file whose config sets `vars` (under its default profile).
pub fn draft(doc: &Value, vars: &Value, opts: &ImportOptions) -> Result<ImportDraft, String> {
    let apis = doc.get("apis").and_then(Value::as_array).ok_or("it has no `apis` list")?;
    if !opts.only.is_empty() && !apis.iter().any(|item| wanted(item, opts)) {
        return Ok(ImportDraft::default());
    }
    refuse_uncarried(doc)?;
    let base = Base::of(doc.get("baseUrl").and_then(Value::as_str).unwrap_or_default(), vars, &opts.file_id);
    let mut found = Found { notes: dropped(doc), ..Found::default() };
    let items: Vec<Map<String, Value>> =
        apis.iter().filter(|item| wanted(item, opts)).map(|item| carried(doc, item)).collect();
    let mut drafted = Vec::new();
    for item in &items {
        drafted.push(api(item, &base.prefix, &mut Secrets { file: &opts.file_id, at: at(item), found: &mut found }));
        used_secrets(item, &at(item), &mut found.secrets);
    }
    used_secrets(&base.reads(), "baseUrl", &mut found.secrets);
    let config = &mut Secrets { file: &opts.file_id, at: CONFIG_FILES[0].to_owned(), found: &mut found };
    let used_vars = used_vars(config_reads(&read_by(&items, &base), vars), base.var.as_ref(), config);
    let group = DraftGroup {
        file_id: opts.file_id.clone(),
        name: doc.get("name").and_then(Value::as_str).map(str::to_owned),
        base_url: Some(base.url),
        config_vars: base.var.into_iter().collect(),
        used_vars,
        apis: drafted,
        ..DraftGroup::default()
    };
    let notes = found.notes.into_iter().map(|message| ImportNote { at: opts.file_id.clone(), message });
    Ok(ImportDraft { groups: vec![group], secrets: found.secrets, notes: notes.collect(), ..ImportDraft::default() })
}

/// The config vars `used`, but the base URL's, each scrubbed as a var is. A map or a list is
/// left out with a note, as a var the copy adds to the config is one line.
fn used_vars(
    used: IndexMap<String, Value>,
    base: Option<&(String, Value)>,
    secrets: &mut Secrets<'_>,
) -> IndexMap<String, Value> {
    let mut carried = IndexMap::new();
    for (name, value) in used.into_iter().filter(|(name, _)| base.is_none_or(|(var, _)| var != name)) {
        if value.is_object() || value.is_array() {
            let note = "holds a map or a list, so it is not copied: add it to the project's config by hand";
            secrets.found.notes.push(format!("var `{name}` {note}"));
            continue;
        }
        let (name, value) = scrubbed_field("var", (name, value), secrets);
        for secret in template_reads(&value.to_string(), "secret") {
            if !secrets.found.secrets.iter().any(|known| known.name == secret) {
                let found_at = format!("{}: var {name} uses it", secrets.at);
                secrets.found.secrets.push(SecretFinding { name: secret, found_at });
            }
        }
        carried.insert(name, value);
    }
    carried
}

/// What reads config vars: the apis, and what the copy writes from the base URL, since the
/// project then needs what that reads as well.
fn read_by(items: &[Map<String, Value>], base: &Base) -> Vec<Map<String, Value>> {
    let mut read = items.to_vec();
    read.push(base.reads());
    read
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

    /// What the copy writes from the base URL, as a map whose templates are what it reads: the
    /// URL as written when it stays, else the origin's value and the path each api's path moves
    /// below, so a var or secret anywhere in the base URL goes with the copy.
    fn reads(&self) -> Map<String, Value> {
        let written = self.var.as_ref().map_or_else(|| json!(self.url), |(_, origin)| json!([origin, self.prefix]));
        Map::from_iter([("baseUrl".to_owned(), written)])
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

/// Refuses a file with a key no api can carry, naming each, so a copy never drops one that
/// changes what it sends.
fn refuse_uncarried(doc: &Value) -> Result<(), String> {
    let keys = refused(doc);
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

/// The draft of `item`: its request keys only where its type takes them, so a plugin's type
/// gets no `path` (D1795), and a `query` or `save` with a value that is not text in `extra`,
/// as written (D1794).
fn api(item: &Map<String, Value>, prefix: &str, secrets: &mut Secrets<'_>) -> DraftApi {
    let text = |key: &str| item.get(key).and_then(Value::as_str).map(str::to_owned);
    let protocol = Protocol::written(item.get("type").and_then(Value::as_str));
    let taken = |key: &str| item.get(key).filter(|_| protocol.takes_api_key(key));
    let method = taken("method").and_then(Value::as_str).and_then(|name| Method::named(&name.to_ascii_uppercase()));
    let path = taken("path").and_then(Value::as_str).unwrap_or_default();
    let vars = fields("var", item.get("vars"), secrets);
    let query = fields("query", taken("query"), secrets);
    let body = item.get("body").map(|body| deep("body", body.clone(), secrets));
    let mut extra: IndexMap<String, Value> = item
        .iter()
        .filter(|(key, _)| !OWN.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), scrubbed(key, value, secrets)))
        .collect();
    DraftApi {
        id: text("id").unwrap_or_default(),
        name: text("name"),
        method: method.unwrap_or(Method::Get),
        path: if protocol.takes_api_key("path") { format!("{prefix}{path}") } else { String::new() },
        vars,
        query: texts("query", query, &mut extra),
        body,
        save: texts("save", object(item.get("save")), &mut extra),
        extra,
        ..DraftApi::default()
    }
}

/// `fields` of the key `key` as text by name when each value is text; else none, and the map
/// goes into `extra` as written, so a `{$cel: …}`, a list or a number keeps its type (D1794).
fn texts(key: &str, fields: IndexMap<String, Value>, extra: &mut IndexMap<String, Value>) -> IndexMap<String, String> {
    let text: Option<IndexMap<String, String>> =
        fields.iter().map(|(name, value)| value.as_str().map(|text| (name.clone(), text.to_owned()))).collect();
    text.unwrap_or_else(|| {
        extra.insert(key.to_owned(), Value::Object(fields.into_iter().collect()));
        IndexMap::new()
    })
}

/// `value` of the key `key` with its secrets replaced: a credential header written out, and, at
/// any depth of any other key that sends something, a value written out under a credential's
/// name and any word too random to be anything but a secret. A check is kept as written.
fn scrubbed(key: &str, value: &Value, secrets: &mut Secrets<'_>) -> Value {
    match key {
        _ if CHECKS.contains(&key) => value.clone(),
        "headers" => Value::Object(fields("header", Some(value), secrets).into_iter().collect()),
        "exchange" => exchange(value, secrets),
        _ => deep(key, value.clone(), secrets),
    }
}

/// An `exchange` with the secrets of each `send` replaced; a `receive` is a check, kept as written.
fn exchange(value: &Value, secrets: &mut Secrets<'_>) -> Value {
    let Some(items) = value.as_array() else { return deep("exchange", value.clone(), secrets) };
    items.iter().map(|item| exchange_item(item, secrets)).collect()
}

fn exchange_item(item: &Value, secrets: &mut Secrets<'_>) -> Value {
    let Some(fields) = item.as_object() else { return deep("exchange", item.clone(), secrets) };
    let field = |(key, value): (&String, &Value)| {
        let kept = if key == "receive" { value.clone() } else { deep("exchange", value.clone(), secrets) };
        (key.clone(), kept)
    };
    Value::Object(fields.iter().map(field).collect())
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

/// Every secret `item`, found at `place`, reads in a template (`${secret.KEY}`,
/// `${ secret.KEY | trim }`, `${default(secret.KEY, '')}`), as one the project must declare.
fn used_secrets(item: &Map<String, Value>, place: &str, secrets: &mut Vec<SecretFinding>) {
    for name in template_reads(&Value::Object(item.clone()).to_string(), "secret") {
        if !secrets.iter().any(|secret| secret.name == name) {
            secrets.push(SecretFinding { name, found_at: format!("{place}: uses it") });
        }
    }
}

fn object(value: Option<&Value>) -> IndexMap<String, Value> {
    value.and_then(Value::as_object).map(|map| map.clone().into_iter().collect()).unwrap_or_default()
}
