//! What the importers' tests read from a draft that was refused, and the introspection type
//! references the GraphQL tests build.

use serde_json::{Value, json};
use vc_interfaces::{ImportDraft, ImportError};

/// Why the file could not be read, of a read refused as invalid.
pub fn reason(result: Result<ImportDraft, ImportError>) -> String {
    match result {
        Err(ImportError::Invalid { reason, .. }) => reason,
        other => panic!("expected an invalid import: {other:?}"),
    }
}

/// An introspection reference to the named type `name` of kind `kind`.
pub fn named(kind: &str, name: &str) -> Value {
    json!({ "kind": kind, "name": name, "ofType": null })
}

/// An introspection `LIST` or `NON_NULL` reference wrapping `inner`.
pub fn wrapped(kind: &str, inner: Value) -> Value {
    let mut out = json!({ "kind": kind, "name": null });
    out["ofType"] = inner;
    out
}
