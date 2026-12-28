//! The GraphQL part of an import draft (D348, D1866): a `type: graphql` api file, the schema
//! copied beside it, and an api per root field.

use indexmap::IndexMap;
use serde_json::Value;

/// The schema of a drafted `graphql` api file, and its apis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DraftGraphql {
    /// The schema file's name beside the api file (`schema.graphql`, `schema.json`), which
    /// `graphql.schema` names.
    pub schema_file: String,
    /// The schema file's text, the source as it was read.
    pub schema: String,
    /// One api per `Query` and `Mutation` root field, in the schema's order.
    pub operations: Vec<DraftOperation>,
}

/// One api of a [`DraftGraphql`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DraftOperation {
    /// The camelCase ID within its file.
    pub id: String,
    /// `graphql.document`: one named operation, its lines as they are written.
    pub document: String,
    /// The api's vars, one per argument, each with a sample of its type.
    pub vars: IndexMap<String, Value>,
    /// `graphql.variables`: each variable of the operation and the template that fills it.
    pub variables: IndexMap<String, String>,
}
