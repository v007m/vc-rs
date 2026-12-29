//! A sample value of a GraphQL input type, for an argument's var.

use serde_json::{Map, Value, json};

use super::schema::{Schema, Ty, name};

/// How deep input objects are filled; deeper ones are `{}`.
const MAX_DEPTH: usize = 3;

/// A sample of `ty`: `"1"` for an `ID`, `""` for a `String` or a custom scalar, `1`, `1.5`,
/// `true`, an enum's first value, an input object's required fields, a list of one.
pub fn sample(schema: &Schema<'_>, ty: &Ty<'_>) -> Value {
    within(schema, ty, MAX_DEPTH)
}

fn within(schema: &Schema<'_>, ty: &Ty<'_>, left: usize) -> Value {
    match ty {
        Ty::NonNull(inner) => within(schema, inner, left),
        Ty::List(inner) => json!([within(schema, inner, left)]),
        Ty::Named(named) => scalar(named).unwrap_or_else(|| typed(schema, named, left)),
    }
}

/// The built-in scalars and the JSON of their samples.
const SCALARS: [(&str, &str); 5] =
    [("ID", "\"1\""), ("String", "\"\""), ("Int", "1"), ("Float", "1.5"), ("Boolean", "true")];

/// A sample of a built-in scalar.
fn scalar(named: &str) -> Option<Value> {
    let (_, sample) = SCALARS.iter().find(|(scalar, _)| *scalar == named)?;
    serde_json::from_str(sample).ok()
}

/// A sample of the schema's type `named`: an enum's first value, an input object's fields while
/// `left` lasts, else text.
fn typed(schema: &Schema<'_>, named: &str, left: usize) -> Value {
    match schema.kind(named) {
        Some("ENUM") => schema.list(named, "enumValues").iter().find_map(name).map_or_else(|| json!(""), |v| json!(v)),
        Some("INPUT_OBJECT") => fields(schema, named, left),
        _ => json!(""),
    }
}

/// The input object `named` with each of its required fields (non-null, with no default) filled
/// while `left` lasts: an optional one, such as a filter's `_and`, `_or` and column comparisons,
/// would only narrow what the call matches, and a field of its own type is never filled.
fn fields(schema: &Schema<'_>, named: &str, left: usize) -> Value {
    let Some(left) = left.checked_sub(1) else { return json!({}) };
    let mut out = Map::new();
    for field in schema.list(named, "inputFields") {
        let defaulted = field.get("defaultValue").is_some_and(|value| !value.is_null());
        let (Some(key), Some(ty)) = (name(field), field.get("type").and_then(Ty::read)) else { continue };
        if ty.required() && !defaulted && ty.named() != named {
            out.insert(key.to_owned(), within(schema, &ty, left));
        }
    }
    Value::Object(out)
}
