//! The draft of a schema: one api file, its base URL the origin the schema was fetched from.

use indexmap::IndexMap;
use serde_json::json;
use vc_interfaces::{
    DraftGraphql, DraftGroup, DraftOperation, ImportDraft, ImportNote, ImportOptions, ImportSource, without_credentials,
};

use super::document::operation;
use super::sample::sample;
use super::schema::{Schema, name};
use crate::naming::{self, camel, free};
use crate::origin::without_user;
use crate::url::split_origin;

/// The origin of a schema read from a file, until the config says where its server is.
const LOCAL: &str = "http://localhost";

/// The draft of `schema`, read from `source` as `text`, copied beside the api file as `file`.
pub fn draft(
    schema: &Schema<'_>,
    (source, text, file): (&ImportSource, &str, &str),
    opts: &ImportOptions,
) -> Result<ImportDraft, String> {
    let operations = operations(schema);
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
    if opts.tests || opts.negative || opts.auth {
        let message = "a GraphQL import drafts no tests; call the apis from a test file".to_owned();
        notes.push(ImportNote { at, message });
    }
    let graphql = DraftGraphql { schema_file: file.to_owned(), schema: text.to_owned(), operations };
    let group = DraftGroup { graphql: Some(graphql), ..group };
    Ok(ImportDraft { groups: vec![group], notes, ..ImportDraft::default() })
}

/// An api per `Query` then `Mutation` root field, in the schema's order, each with a var per
/// argument holding a sample of its type.
fn operations(schema: &Schema<'_>) -> Vec<DraftOperation> {
    let mut operations: Vec<DraftOperation> = Vec::new();
    for (keyword, root) in ["query", "mutation"].into_iter().zip(schema.roots) {
        for field in root.map(|root| schema.list(root, "fields")).unwrap_or_default() {
            let Some((document, arguments)) = operation(schema, keyword, field) else { continue };
            let taken = |id: &str| operations.iter().any(|drafted| drafted.id == id);
            let id = free(&usable(name(field).unwrap_or_default(), keyword), operations.len(), taken);
            let mut drafted = DraftOperation { id, document, ..DraftOperation::default() };
            for (arg, ty) in arguments {
                let wanted = var_name(arg, &drafted.id);
                let var = free(&wanted, drafted.vars.len(), |var| drafted.vars.contains_key(var));
                drafted.vars.insert(var.clone(), sample(schema, &ty));
                drafted.variables.insert(arg.to_owned(), format!("${{var.{var}}}"));
            }
            operations.push(drafted);
        }
    }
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

/// The api file `file_id`, its base URL the origin of `location`, else [`LOCAL`] with a note.
fn group(file_id: &str, location: &str, notes: &mut Vec<ImportNote>) -> DraftGroup {
    let var = format!("{}Url", camel(file_id));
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
