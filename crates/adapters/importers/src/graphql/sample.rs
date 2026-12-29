//! A sample value of a GraphQL input type, for an argument's var.

use serde_json::{Map, Value, json};

use super::schema::{Schema, Ty, name};

/// How deep input objects are filled at most, past any real schema's nesting: a guard against
/// a pathological one, not a limit on a required chain. Deeper ones are `{}`.
const MAX_DEPTH: usize = 32;

/// A sample of `ty`: `"1"` for an `ID`, `""` for a `String` or a custom scalar, `1`, `1.5`,
/// `true`, an enum's first value, an input object's required fields, a list of one (or `[]`
/// of an input object already being filled, as `children: [TreeInput!]!` needs).
pub fn sample(schema: &Schema<'_>, ty: &Ty<'_>) -> Value {
    within(schema, ty, &mut Vec::new())
}

/// A sample of `ty` inside the input objects `path` is filling.
fn within<'a>(schema: &Schema<'a>, ty: &Ty<'a>, path: &mut Vec<&'a str>) -> Value {
    match ty {
        Ty::NonNull(inner) => within(schema, inner, path),
        Ty::List(inner) if path.contains(&inner.named()) => json!([]),
        Ty::List(inner) => json!([within(schema, inner, path)]),
        Ty::Named(named) => scalar(named).unwrap_or_else(|| typed(schema, named, path)),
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

/// A sample of the schema's type `named`: an enum's first value, an input object's required
/// fields, else text.
fn typed<'a>(schema: &Schema<'a>, named: &'a str, path: &mut Vec<&'a str>) -> Value {
    match schema.kind(named) {
        Some("ENUM") => schema.list(named, "enumValues").iter().find_map(name).map_or_else(|| json!(""), |v| json!(v)),
        Some("INPUT_OBJECT") => fields(schema, named, path),
        _ => json!(""),
    }
}

/// The input object `named` with each of its required fields (non-null, with no default)
/// filled: an optional one, such as a filter's `_and`, `_or` and column comparisons, would only
/// narrow what the call matches. A required list of an input object being filled is `[]`; a
/// required field that is itself an input object being filled (`parent: TreeInput!`) cannot be
/// satisfied, as GraphQL forbids, and is left out.
fn fields<'a>(schema: &Schema<'a>, named: &'a str, path: &mut Vec<&'a str>) -> Value {
    if path.len() >= MAX_DEPTH {
        return json!({});
    }
    path.push(named);
    let mut out = Map::new();
    for field in schema.list(named, "inputFields") {
        let defaulted = field.get("defaultValue").is_some_and(|value| !value.is_null());
        let (Some(key), Some(ty)) = (name(field), field.get("type").and_then(Ty::read)) else { continue };
        let listed = matches!(&ty, Ty::NonNull(inner) if matches!(**inner, Ty::List(_)));
        let looped = !listed && path.contains(&ty.named());
        if ty.required() && !defaulted && !looped {
            out.insert(key.to_owned(), within(schema, &ty, path));
        }
    }
    path.pop();
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::sample;
    use crate::graphql::schema::{Schema, Ty};

    fn named(kind: &str, name: &str) -> Value {
        json!({ "kind": kind, "name": name, "ofType": null })
    }

    fn wrapped(kind: &str, inner: Value) -> Value {
        let mut out = json!({ "kind": kind, "name": null });
        out["ofType"] = inner;
        out
    }

    fn input(name: &str, fields: &[(&str, Value)]) -> Value {
        let fields: Vec<Value> = fields.iter().map(|(field, ty)| json!({ "name": field, "type": ty })).collect();
        json!({ "kind": "INPUT_OBJECT", "name": name, "inputFields": fields })
    }

    fn required(kind: &str, name: &str) -> Value {
        wrapped("NON_NULL", named(kind, name))
    }

    #[test]
    fn a_required_list_of_its_own_type_is_empty_and_a_required_chain_is_filled_to_its_end() {
        let tree = input(
            "TreeInput",
            &[
                ("name", required("SCALAR", "String")),
                ("children", wrapped("NON_NULL", wrapped("LIST", required("INPUT_OBJECT", "TreeInput")))),
                ("parent", named("INPUT_OBJECT", "TreeInput")),
            ],
        );
        let chain: Vec<Value> = (0..5)
            .map(|level| {
                let (field, ty) = if level < 4 {
                    ("next", required("INPUT_OBJECT", &format!("Level{}", level + 1)))
                } else {
                    ("last", required("SCALAR", "Int"))
                };
                input(&format!("Level{level}"), &[(field, ty)])
            })
            .collect();
        let types: Vec<Value> = std::iter::once(tree).chain(chain).collect();
        let root = json!({ "__schema": { "types": types } });
        let schema = Schema::read(&root).unwrap();
        let tree_ty = Ty::Named("TreeInput");
        assert_eq!(sample(&schema, &tree_ty), json!({ "name": "", "children": [] }));
        let deep = json!({ "next": { "next": { "next": { "next": { "last": 1 } } } } });
        assert_eq!(sample(&schema, &Ty::Named("Level0")), deep);
    }
}
