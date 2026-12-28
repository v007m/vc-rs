//! The draft of a schema: one api file, its base URL the origin the schema was fetched from.

use indexmap::IndexMap;
use serde_json::json;
use vc_interfaces::{
    DraftGraphql, DraftGroup, DraftOperation, ImportDraft, ImportNote, ImportOptions, ImportSource, without_credentials,
};

use super::document::Writer;
use super::sample::sample;
use super::schema::{Schema, name};
use crate::naming::{self, camel, free};
use crate::origin::without_user;
use crate::url::split_origin;

/// The origin of a schema read from a file, until the config says where its server is.
const LOCAL: &str = "http://localhost";

/// Why a field is left out when its type, or an argument it needs, cannot be read: nested more
/// than 16 wrappers deep, or not a GraphQL name.
const UNREAD: &str = "the type of the field or of an argument it needs could not be read";

/// The draft of `schema`, read from `source` as `text`, copied beside the api file as `file`.
pub fn draft(
    schema: &Schema<'_>,
    (source, text, file): (&ImportSource, &str, &str),
    opts: &ImportOptions,
) -> Result<ImportDraft, String> {
    let mut unread = Vec::new();
    let operations = operations(schema, &base_var(&opts.file_id), &mut unread);
    if operations.is_empty() {
        return Err("it defines no `Query` or `Mutation` field".to_owned());
    }
    let mut notes = Vec::new();
    let group = group(&opts.file_id, &source.location, &mut notes);
    let at = without_credentials(&source.location);
    for field in schema.roots[2].map(|root| schema.list(root, "fields")).unwrap_or_default() {
        let message = "not drafted: vc sends queries and mutations over HTTP".to_owned();
        notes.push(ImportNote { at: format!("subscription {}", name(field).unwrap_or_default()), message });
    }
    notes.extend(unread);
    if opts.tests || opts.negative || opts.auth {
        let message = "a GraphQL import drafts no tests; call the apis from a test file".to_owned();
        notes.push(ImportNote { at, message });
    }
    let graphql = DraftGraphql { schema_file: file.to_owned(), schema: text.to_owned(), operations };
    let group = DraftGroup { graphql: Some(graphql), ..group };
    Ok(ImportDraft { groups: vec![group], notes, ..ImportDraft::default() })
}

/// An api per `Query` then `Mutation` root field, in the schema's order, each with a var per
/// argument holding a sample of its type; a note in `unread` for each field left out because
/// its type, or an argument it needs, could not be read. No var takes the name `base`, the
/// config var behind the file's `baseUrl`, since an api's var would hide it there.
fn operations(schema: &Schema<'_>, base: &str, unread: &mut Vec<ImportNote>) -> Vec<DraftOperation> {
    let mut operations: Vec<DraftOperation> = Vec::new();
    let mut writer = Writer::new(schema);
    for (keyword, root) in ["query", "mutation"].into_iter().zip(schema.roots) {
        for field in root.map(|root| schema.list(root, "fields")).unwrap_or_default() {
            let Some((document, arguments)) = writer.operation(keyword, field) else {
                let at = name(field).map(|name| format!("{keyword} {name}"));
                unread.extend(at.map(|at| ImportNote { at, message: format!("not drafted: {UNREAD}") }));
                continue;
            };
            let taken = |id: &str| operations.iter().any(|drafted| drafted.id == id);
            let id = free(&usable(name(field).unwrap_or_default(), keyword), operations.len(), taken);
            let mut drafted = DraftOperation { id, document, ..DraftOperation::default() };
            for (arg, ty) in arguments {
                let wanted = var_name(arg, &drafted.id);
                let var = free(&wanted, drafted.vars.len() + 1, |var| var == base || drafted.vars.contains_key(var));
                drafted.vars.insert(var.clone(), sample(schema, &ty));
                drafted.variables.insert(arg.to_owned(), format!("${{var.{var}}}"));
            }
            operations.push(drafted);
        }
    }
    let selected = writer.unread.into_iter().map(|at| ImportNote { at, message: format!("not selected: {UNREAD}") });
    unread.extend(selected);
    operations
}

/// The var an argument `arg` of the api `id` reads: `<id>Id` for an `id`, else the argument,
/// or `<id>Arg` for one with no letter or digit (`_`).
fn var_name(arg: &str, id: &str) -> String {
    if arg == "id" { format!("{id}Id") } else { usable(arg, &format!("{id} arg")) }
}

/// `name` in camelCase, or `fallback` in camelCase when it has no letter or digit, as a
/// placeholder field `_` has none.
fn usable(name: &str, fallback: &str) -> String {
    let camel = camel(name);
    if camel.is_empty() { naming::camel(fallback) } else { camel }
}

/// The config var that holds the base URL of the api file `file_id`: `<fileId>Url`.
fn base_var(file_id: &str) -> String {
    format!("{}Url", camel(file_id))
}

/// The api file `file_id`, its base URL the origin of `location`, else [`LOCAL`] with a note.
fn group(file_id: &str, location: &str, notes: &mut Vec<ImportNote>) -> DraftGroup {
    let var = base_var(file_id);
    let mut said = Vec::new();
    let origin = if let Some((origin, _)) = split_origin(location) {
        without_user(origin, &mut said)
    } else {
        said.push(format!("the schema names no server; set `{var}` in the config to its origin"));
        LOCAL.to_owned()
    };
    notes.extend(said.into_iter().map(|message| ImportNote { at: without_credentials(location), message }));
    DraftGroup {
        file_id: file_id.to_owned(),
        base_url: Some(format!("${{var.{var}}}")),
        config_vars: IndexMap::from([(var, json!(origin))]),
        ..DraftGroup::default()
    }
}
