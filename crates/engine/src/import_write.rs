//! An importer's draft as definition files: a new api file with its `source`, a test file for
//! the generated tests, the config's base-URL var and the spec snapshot `openapi/<fileId>.yaml`.
//! A protocol's api file (gRPC, GraphQL) is written by its [`Drafted`] strategy.

use serde_json::{Map, Value, json};
use vc_interfaces::{
    DraftApi, DraftBefore, DraftCleanup, DraftExample, DraftGraphql, DraftGroup, DraftGrpc, DraftRpc, DraftTest,
    ImportDraft,
};
use vc_model::{FileKind, Method, Protocol};

use crate::authoring::{Authoring, refused};
use crate::create::{derived_path, header, sentence};
use crate::create_api::base_var;
use crate::edit::FileChange;
use crate::snapshot_guard::snapshot_path;
use crate::yaml_out::{body, entry, fields_item};
use crate::{Changes, EngineError, ImportRequest, import_graphql, import_titles};

/// The file ID the generated tests go in, under the api file's.
const TESTS: &str = "openapi";

/// The files `draft` becomes, each still to pass the compile guard, and the snapshot, which
/// the guard does not read.
pub fn drafted(
    project: &Authoring,
    draft: &ImportDraft,
    request: &ImportRequest,
) -> Result<(Changes, Vec<FileChange>), EngineError> {
    let mut files = Vec::new();
    let mut snapshots = Vec::new();
    for group in &draft.groups {
        files.extend(group_files(project, group, draft.snapshot.as_ref().map(|_| request))?);
        snapshots.extend(draft.snapshot.as_ref().map(|doc| snapshot(&group.file_id, &request.source, doc)));
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let drafted = |group: &DraftGroup| protocol(group).map_or(0, Drafted::count);
    let count: usize = draft.groups.iter().map(|group| group.apis.len() + drafted(group)).sum();
    let mut titles = vec![import_titles::heading(count, &request.source)];
    titles.extend(draft.notes.iter().map(|note| format!("{}: {}", note.at, note.message)));
    Ok((Changes { files, titles }, snapshots))
}

/// `synced` is the request whose spec the api file's `source` names; none for a draft of no spec.
/// A pasted spec (one given as text) has no file to sync from, so its api file has no `source`.
fn group_files(
    project: &Authoring,
    group: &DraftGroup,
    synced: Option<&ImportRequest>,
) -> Result<Vec<FileChange>, EngineError> {
    let id = &group.file_id;
    if project.find(FileKind::Api, id).is_some() {
        return Err(refused(
            format!("`{id}` already has an api file"),
            &format!("`vc sync {id}` merges the spec into it"),
        ));
    }
    let mut files = Vec::new();
    let mut base = group.base_url.clone().unwrap_or_default();
    if let Some((draft_var, origin)) = group.config_vars.iter().next() {
        let (var, change) = base_var(project, id, origin.as_str().unwrap_or_default())?;
        base = base.replace(&format!("${{var.{draft_var}}}"), &format!("${{var.{var}}}"));
        files.extend(change);
    }
    let fetched = synced.filter(|request| request.text.is_none());
    let api = new_file(FileKind::Api, id, &api_file(group, &base, fetched))?;
    files.extend(protocol(group).map(|drafted| drafted.beside(&api.path)).unwrap_or_default());
    files.push(api);
    if !group.tests.is_empty() {
        files.push(tests_file(project, group, synced.is_some())?);
    }
    Ok(files)
}

/// The test file of `group`'s generated tests; with `snapshotted`, their schemas name the
/// spec snapshot by its path from the test file.
fn tests_file(project: &Authoring, group: &DraftGroup, snapshotted: bool) -> Result<FileChange, EngineError> {
    let tests_id = format!("{}.{TESTS}", group.file_id);
    if project.find(FileKind::Test, &tests_id).is_some() {
        return Err(refused(format!("`{tests_id}` exists"), "import without `--tests`, `--negative` and `--auth`"));
    }
    let path = derived_path(FileKind::Test, &tests_id)?.to_string();
    let up = "../".repeat(path.matches('/').count());
    let spec = snapshotted.then(|| format!("{up}{}", snapshot_path(&group.file_id)));
    new_file(FileKind::Test, &tests_id, &test_file(&group.tests, spec.as_deref()))
}

pub fn new_file(kind: FileKind, id: &str, text: &str) -> Result<FileChange, EngineError> {
    let path = derived_path(kind, id)?.to_string();
    Ok(FileChange { path, before: None, after: format!("{}{text}", header(kind, id)), moved_from: None })
}

pub fn api_file(group: &DraftGroup, base: &str, synced: Option<&ImportRequest>) -> String {
    let mut out = String::new();
    if let Some(name) = &group.name {
        entry(&mut out, 0, ("name", &json!(name)));
    }
    let drafted = protocol(group);
    if let Some(drafted) = drafted {
        entry(&mut out, 0, ("type", &json!(drafted.kind())));
    }
    entry(&mut out, 0, ("baseUrl", &json!(base)));
    if let Some(drafted) = drafted {
        drafted.block(&mut out);
    }
    if let Some(request) = synced {
        out.push_str("source:\n");
        let from_root = !request.source.contains("://") && !request.source.starts_with('/');
        let written = if from_root { format!("/{}", request.source) } else { request.source.clone() };
        entry(&mut out, 2, (&request.kind, &json!(written)));
        if !request.headers.is_empty() {
            out.push_str("  headers:\n");
            request.headers.iter().for_each(|(name, value)| entry(&mut out, 4, (name, &json!(value))));
        }
        for (key, values) in [("include", &request.include), ("operations", &request.only)] {
            if !values.is_empty() {
                entry(&mut out, 2, (key, &json!(values)));
            }
        }
    }
    out.push_str("\napis:\n");
    group.apis.iter().for_each(|item| api(&mut out, item));
    if let Some(drafted) = drafted {
        drafted.items(&mut out);
    }
    out
}

/// What a protocol's drafted api file writes beside the house keys: its `type`, its block,
/// its apis and the files it names (D1866).
pub trait Drafted {
    /// The file's `type`.
    fn kind(&self) -> &'static str;

    /// The protocol's file-level block (`grpc:`, `graphql:`).
    fn block(&self, out: &mut String);

    /// Its apis, as items of `apis`.
    fn items(&self, out: &mut String);

    /// How many apis it drafts.
    fn count(&self) -> usize;

    /// The files written beside the api file at `api_path`.
    fn beside(&self, _api_path: &str) -> Vec<FileChange> {
        Vec::new()
    }
}

/// The protocol `group` drafts an api file of, if any.
fn protocol(group: &DraftGroup) -> Option<&dyn Drafted> {
    let grpc = group.grpc.as_ref().map(|grpc| grpc as &dyn Drafted);
    grpc.or_else(|| group.graphql.as_ref().map(|graphql| graphql as &dyn Drafted))
}

impl Drafted for DraftGrpc {
    fn kind(&self) -> &'static str {
        "grpc"
    }

    /// The service, and the `.proto` it is in or `reflection: true`.
    fn block(&self, out: &mut String) {
        out.push_str("grpc:\n");
        entry(out, 2, ("service", &json!(self.service)));
        match &self.proto {
            Some(proto) => entry(out, 2, ("proto", &json!(proto))),
            None => entry(out, 2, ("reflection", &json!(true))),
        }
    }

    fn items(&self, out: &mut String) {
        self.rpcs.iter().for_each(|rpc| fields_item(out, 2, &rpc_fields(rpc)));
    }

    fn count(&self) -> usize {
        self.rpcs.len()
    }
}

impl Drafted for DraftGraphql {
    fn kind(&self) -> &'static str {
        "graphql"
    }

    fn block(&self, out: &mut String) {
        import_graphql::block(out, self);
    }

    fn items(&self, out: &mut String) {
        self.operations.iter().for_each(|operation| import_graphql::item(out, operation));
    }

    fn count(&self) -> usize {
        self.operations.len()
    }

    fn beside(&self, api_path: &str) -> Vec<FileChange> {
        vec![import_graphql::schema_file(api_path, self)]
    }
}

/// One rpc's api: `id`, `name`, `grpc`, `body` and `exchange`.
fn rpc_fields(rpc: &DraftRpc) -> Vec<(&'static str, Value)> {
    let name = rpc.name.clone().unwrap_or_else(|| sentence(&rpc.id));
    let mut fields = vec![("id", json!(rpc.id)), ("name", json!(name)), ("grpc", json!({ "rpc": rpc.rpc }))];
    fields.extend(rpc.body.clone().map(|body| ("body", body)));
    if !rpc.exchange.is_empty() {
        fields.push(("exchange", json!(rpc.exchange)));
    }
    fields
}

/// One api in the house key order (D139): `id`, `name`, `method`, `path`, `vars`, `query`,
/// `headers`, `body`, `save`, `cleanup`, `operationId`.
fn api(out: &mut String, api: &DraftApi) {
    fields_item(out, 2, &all_fields(api));
}

/// [`api_fields`], then the keys the draft copied as written (D1709), each once.
pub fn all_fields(api: &DraftApi) -> Vec<(&str, Value)> {
    let mut fields: Vec<(&str, Value)> = api_fields(api);
    for (key, value) in &api.extra {
        if !fields.iter().any(|(known, _)| known == key) {
            fields.push((key.as_str(), value.clone()));
        }
    }
    fields
}

/// The fields of `api`, in that order; no `path` when its type, a copy's `type`, takes none: an
/// api of a plugin's type (D1795).
pub fn api_fields(api: &DraftApi) -> Vec<(&'static str, Value)> {
    let mut fields =
        vec![("id", json!(api.id)), ("name", json!(api.name.clone().unwrap_or_else(|| sentence(&api.id))))];
    if api.method != Method::Get {
        fields.push(("method", json!(api.method.name())));
    }
    if Protocol::written(api.extra.get("type").and_then(Value::as_str)).takes_api_key("path") {
        fields.push(("path", json!(api.path)));
    }
    if !api.vars.is_empty() {
        fields.push(("vars", json!(api.vars)));
    }
    if !api.query.is_empty() {
        fields.push(("query", json!(api.query)));
    }
    if let Some(content_type) = &api.content_type {
        fields.push(("headers", json!({ "content-type": content_type })));
    }
    fields.extend(api.body.clone().map(|body| ("body", body)));
    if !api.save.is_empty() {
        fields.push(("save", json!(api.save)));
    }
    fields.extend(api.cleanup.as_ref().map(|undo| ("cleanup", cleanup(undo))));
    fields.extend(api.operation_id.as_ref().map(|op| ("operationId", json!(op))));
    fields
}

/// `cleanup`: its `call`, and its `vars` when it has any.
fn cleanup(cleanup: &DraftCleanup) -> Value {
    let mut fields = Map::new();
    fields.insert("call".to_owned(), json!(cleanup.call));
    if !cleanup.vars.is_empty() {
        fields.insert("vars".to_owned(), json!(cleanup.vars));
    }
    Value::Object(fields)
}

/// `spec` is the spec snapshot's path from the test file, for the tests' schemas.
fn test_file(tests: &[DraftTest], spec: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str("tests:\n");
    for item in tests {
        test(&mut out, item, spec);
    }
    out
}

/// One test in the shape's key order: `id`, `name`, `before`, `call`, `examples`, `skip`,
/// `vars`, `auth`, `body`, `expect`. A JSON map's keys are sorted, so a row's `name` and
/// `expect.status` are written first by hand.
fn test(out: &mut String, test: &DraftTest, spec: Option<&str>) {
    let mut head = vec![("id", json!(test.id)), ("name", json!(test.name))];
    if !test.before.is_empty() {
        head.push(("before", Value::Array(test.before.iter().map(before).collect())));
    }
    head.push(("call", json!(test.call)));
    fields_item(out, 2, &head);
    examples(out, &test.examples);
    for (key, value) in middle(test) {
        entry(out, 4, (key, &value));
    }
    out.push_str("    expect:\n");
    entry(out, 6, ("status", &json!(test.status)));
    if let (Some(spec), Some(pointer)) = (spec, &test.schema) {
        entry(out, 6, ("body", &json!({ "schema": { "$file": format!("{spec}#{pointer}") } })));
    }
}

/// A `before` action: its `call`, and `cleanup: false` when the test's own call removes the item.
fn before(action: &DraftBefore) -> Value {
    if action.keep { json!({ "call": action.call, "cleanup": false }) } else { json!({ "call": action.call }) }
}

/// `examples`, each row's `name` before its `body`.
fn examples(out: &mut String, rows: &[DraftExample]) {
    if rows.is_empty() {
        return;
    }
    out.push_str("    examples:\n");
    for row in rows {
        fields_item(out, 6, &[("name", json!(row.name)), ("body", row.body.clone())]);
    }
}

/// The fields between `examples` and `expect`: `skip`, `vars`, `auth` and `body`.
fn middle(test: &DraftTest) -> Vec<(&'static str, Value)> {
    let mut fields = Vec::new();
    fields.extend(test.skip.as_ref().map(|reason| ("skip", json!({ "reason": reason }))));
    if !test.vars.is_empty() {
        fields.push(("vars", json!(test.vars)));
    }
    if test.no_auth {
        fields.push(("auth", json!("none")));
    }
    fields.extend(test.body.clone().map(|body| ("body", body)));
    fields
}

pub fn snapshot(file_id: &str, source: &str, doc: &Value) -> FileChange {
    let mut after = format!(
        "# Snapshot of {source} as OpenAPI 3.1, written by `vc import` and `vc sync`.\n\
         # `vc sync {file_id}` merges against it: commit it, and do not edit it.\n"
    );
    body(&mut after, 0, doc);
    FileChange { path: snapshot_path(file_id), before: None, after, moved_from: None }
}

#[cfg(test)]
#[path = "import_write_tests.rs"]
mod tests;
