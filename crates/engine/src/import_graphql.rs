//! `vc import graphql` (D348, D1866): a `type: graphql` api file from a schema, an api per root
//! field, with the schema copied beside it under the name its `graphql.schema` gives.

use serde_json::json;
use vc_interfaces::{DraftGraphql, DraftOperation, ImportDraft};

use crate::authoring::{Authoring, refused};
use crate::create::sentence;
use crate::edit::FileChange;
use crate::yaml_out::{entry, fields_item};
use crate::{Changes, Engine, EngineError, ImportRequest, import_write};

impl Engine {
    /// As [`Engine::import`], for a draft of GraphQL api files: each is written with its schema
    /// file, and refused when a file is at a path it would write.
    pub(crate) fn graphql_import(
        &self,
        project: &Authoring,
        (draft, request): (&ImportDraft, &ImportRequest),
    ) -> Result<Changes, EngineError> {
        let (changes, _) = import_write::drafted(project, draft, request)?;
        let taken = changes.files.iter().find(|file| file.before.is_none() && self.kept_text(&file.path).is_some());
        if let Some(file) = taken {
            let help = "import under another `--id`, or move that file away first";
            return Err(refused(format!("`{}` exists", file.path), help));
        }
        self.guarded(project, changes)
    }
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
