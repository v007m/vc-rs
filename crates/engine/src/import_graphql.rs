//! `vc import graphql` (D348, D1866): a `type: graphql` api file from a schema, an api per root
//! field, with the schema copied beside it under the name its `graphql.schema` gives.

use std::collections::BTreeSet;

use serde_json::json;
use vc_interfaces::{DraftGraphql, DraftGroup, DraftOperation, ImportDraft};
use vc_model::SourceFileId;
use vc_parser::Syntax;

use crate::authoring::{Authoring, refused};
use crate::create::sentence;
use crate::create_api::{LOCAL, base_name, base_var, config};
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
        if let Some(reason) = draft.groups.iter().filter_map(|group| group.graphql.as_ref()).find_map(unreadable) {
            let help = "fix that in the schema, or save it as SDL (`.graphql`) and import that";
            let source = request.shown_source();
            return Err(refused(format!("`{source}` cannot be copied as the api file's schema: {reason}"), help));
        }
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
        let Some((var, added)) = base_of(project, group, &set)? else { continue };
        let last = group.file_id.rsplit('.').next().unwrap_or_default().to_owned();
        if let Some(graphql) = &mut group.graphql {
            graphql.schema_file = format!("{last}.{}", graphql.schema_file);
            for operation in &mut graphql.operations {
                renamed(operation, &var);
                operation.vars.retain(|name, _| !set.contains(name));
            }
        }
        if added {
            unset = Some(var);
        }
    }
    Ok((draft, unset))
}

/// A base-URL config var's name, and whether the import adds it holding the placeholder.
type BaseVar = (String, bool);

/// The config var `group`'s `baseUrl` reads, and whether it is added holding the placeholder
/// [`LOCAL`], so the user is told to set it; none for a group with no base-URL var. A schema
/// read from a file has only that placeholder, so a `<last word>Url` the config or a profile
/// already sets (one per environment, say) is read as it is: `group` then names it and needs
/// no config change.
fn base_of(
    project: &Authoring,
    group: &mut DraftGroup,
    set: &BTreeSet<String>,
) -> Result<Option<BaseVar>, EngineError> {
    let Some((draft_var, origin)) = group.config_vars.iter().next() else { return Ok(None) };
    let (draft_var, origin) = (draft_var.clone(), origin.as_str().unwrap_or_default().to_owned());
    let named = base_name(&group.file_id);
    if origin == LOCAL && set.contains(&named) {
        let base = group.base_url.take().unwrap_or_default();
        group.base_url = Some(base.replace(&format!("${{var.{draft_var}}}"), &format!("${{var.{named}}}")));
        group.config_vars.clear();
        return Ok(Some((named, false)));
    }
    let (var, added) = base_var(project, &group.file_id, &origin)?;
    Ok(Some((var, origin == LOCAL && added.is_some())))
}

/// What vc's schema reader refuses in the introspection result `graphql` copies, which would
/// leave the api file naming a schema `vc check` cannot read; none for SDL, which the engine
/// has already read, and for a copy it reads.
fn unreadable(graphql: &DraftGraphql) -> Option<String> {
    let json =
        std::path::Path::new(&graphql.schema_file).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if !json {
        return None;
    }
    let (root, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Json, &graphql.schema);
    vc_parser::schema_from_introspection(&root?).err().map(|problem| problem.message)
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
