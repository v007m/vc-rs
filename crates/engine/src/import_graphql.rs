//! `vc import graphql` (D348, D1866): a `type: graphql` api file from a schema, an api per root
//! field, with the schema copied beside it under the name its `graphql.schema` gives.

use serde_json::{Value, json};
use vc_interfaces::{DraftGraphql, DraftOperation, ImportDraft};

use crate::authoring::{Authoring, refused};
use crate::create::sentence;
use crate::create_api::{LOCAL, base_var, config};
use crate::create_vars::vars_set;
use crate::edit::FileChange;
use crate::yaml_out::{entry, fields_item};
use crate::{Changes, Engine, EngineError, ImportRequest, import_write};

impl Engine {
    /// As [`Engine::import`], for a draft of GraphQL api files: each is written with its schema
    /// copy `<last word>.schema.graphql` (or `.json`) beside it, an identical copy already there
    /// reused, and refused when another file is at a path it would write.
    pub(crate) fn graphql_import(
        &self,
        project: &Authoring,
        (draft, request): (&ImportDraft, &ImportRequest),
    ) -> Result<Changes, EngineError> {
        let (draft, unset) = settled(project, draft)?;
        let (mut changes, _) = import_write::drafted(project, &draft, request)?;
        changes.files.retain(|file| file.before.is_some() || self.kept_text(&file.path).as_ref() != Some(&file.after));
        let at = request.shown_source();
        let said =
            unset.map(|var| format!("{at}: the schema names no server; set `{var}` in the config to its origin"));
        changes.titles.splice(1..1, said);
        let taken = changes.files.iter().find(|file| file.before.is_none() && self.kept_text(&file.path).is_some());
        if let Some(file) = taken {
            let help = "move that file away, or import under an `--id` whose last word differs";
            return Err(refused(format!("`{}` exists and holds another file", file.path), help));
        }
        self.guarded(project, changes)
    }
}

/// `draft` as the project takes it: each schema copy named after its file ID's last word, so
/// two imports into one folder do not collide; no api var hiding a var the config or a profile
/// sets, since an api's var outranks it where headers, auth and the base URL render: one named
/// as the config var its file's `baseUrl` reads (the one [`base_var`] picks) is renamed, any
/// other the config sets is dropped so its `variables` entry reads the config's. Also that base
/// var's name when it is added holding the placeholder [`LOCAL`], for the note to set it.
fn settled(project: &Authoring, draft: &ImportDraft) -> Result<(ImportDraft, Option<String>), EngineError> {
    let mut draft = draft.clone();
    let mut unset = None;
    let set = vars_set(Authoring::open(config(project)?)?.document.root());
    for group in &mut draft.groups {
        let Some(origin) = group.config_vars.values().next().and_then(Value::as_str) else { continue };
        let (var, added) = base_var(project, &group.file_id, origin)?;
        let last = group.file_id.rsplit('.').next().unwrap_or_default().to_owned();
        if let Some(graphql) = &mut group.graphql {
            graphql.schema_file = format!("{last}.{}", graphql.schema_file);
            for operation in &mut graphql.operations {
                renamed(operation, &var);
                operation.vars.retain(|name, _| !set.contains(name));
            }
        }
        if origin == LOCAL && added.is_some() {
            unset = Some(var);
        }
    }
    Ok((draft, unset))
}

/// `operation` with its var `var`, if it has one, renamed to the first of `<var>2`, `<var>3`…
/// it does not have, and the variables that read it reading that.
fn renamed(operation: &mut DraftOperation, var: &str) {
    if !operation.vars.contains_key(var) {
        return;
    }
    let free = (2..=operation.vars.len() + 2)
        .map(|n| format!("{var}{n}"))
        .find(|name| !operation.vars.contains_key(name))
        .unwrap_or_default();
    let vars = std::mem::take(&mut operation.vars);
    operation.vars =
        vars.into_iter().map(|(name, value)| (if name == var { free.clone() } else { name }, value)).collect();
    let (from, to) = (format!("${{var.{var}}}"), format!("${{var.{free}}}"));
    operation
        .variables
        .values_mut()
        .filter(|template| **template == from)
        .for_each(|template| template.clone_from(&to));
}

/// The `graphql` block: the schema file beside the api file.
pub fn block(out: &mut String, graphql: &DraftGraphql) {
    out.push_str("graphql:\n");
    entry(out, 2, ("schema", &json!({ "$file": graphql.schema_file })));
}

/// One root field's api: `id`, `name`, `vars`, then `graphql` with the document as a literal
/// block and the variables that fill it.
pub fn item(out: &mut String, operation: &DraftOperation) {
    let mut fields = vec![("id", json!(operation.id)), ("name", json!(sentence(&operation.id)))];
    if !operation.vars.is_empty() {
        fields.push(("vars", json!(operation.vars)));
    }
    fields_item(out, 2, &fields);
    out.push_str("    graphql:\n      document: |\n");
    for line in operation.document.lines() {
        out.push_str("        ");
        out.push_str(line);
        out.push('\n');
    }
    if !operation.variables.is_empty() {
        entry(out, 6, ("variables", &json!(operation.variables)));
    }
}

/// The schema file beside the api file at `api_path`, as it was read.
pub fn schema_file(api_path: &str, graphql: &DraftGraphql) -> FileChange {
    let folder = api_path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let path =
        if folder.is_empty() { graphql.schema_file.clone() } else { format!("{folder}/{}", graphql.schema_file) };
    FileChange { path, before: None, after: graphql.schema.clone(), moved_from: None }
}

#[cfg(test)]
#[path = "import_graphql_tests.rs"]
mod tests;
