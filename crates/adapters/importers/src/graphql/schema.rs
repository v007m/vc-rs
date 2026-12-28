//! An introspection result, `{"__schema": …}` or `{"data": {"__schema": …}}`, read as the
//! types and root fields a draft needs.

use std::collections::HashMap;

use serde_json::Value;

/// How deep a type reference's wrappers are read; a deeper one is not read.
const MAX_WRAPPERS: usize = 16;

/// The types of a schema by name, and its root types' names.
pub struct Schema<'a> {
    types: HashMap<&'a str, &'a Value>,
    /// The `query`, `mutation` and `subscription` root types, where the schema has them.
    pub roots: [Option<&'a str>; 3],
}

/// A field or an argument's type: a named type, a list of one, or a non-null one.
#[derive(Debug, PartialEq, Eq)]
pub enum Ty<'a> {
    Named(&'a str),
    List(Box<Self>),
    NonNull(Box<Self>),
}

impl<'a> Schema<'a> {
    /// The schema in `root`; `None` when it holds no `__schema` with a `types` list.
    pub fn read(root: &'a Value) -> Option<Self> {
        let schema = root.get("data").unwrap_or(root).get("__schema")?;
        let types = schema.get("types")?.as_array()?;
        let named = |ty: &'a Value| Some((name(ty)?, ty));
        let root_name = |key: &str| name(schema.get(key)?);
        let roots = ["queryType", "mutationType", "subscriptionType"].map(root_name);
        Some(Self { types: types.iter().filter_map(named).collect(), roots })
    }

    /// The `key` list (`fields`, `inputFields`, `enumValues`) of the type `name`; none when it
    /// has no such list.
    pub fn list(&self, name: &str, key: &str) -> &'a [Value] {
        let list = self.types.get(name).and_then(|ty| ty.get(key)).and_then(Value::as_array);
        list.map_or(&[], Vec::as_slice)
    }

    /// The kind of the type `name` (`OBJECT`, `ENUM`, …).
    pub fn kind(&self, name: &str) -> Option<&'a str> {
        self.types.get(name)?.get("kind")?.as_str()
    }
}

impl<'a> Ty<'a> {
    /// The type `value` (an introspection `__Type` reference) names.
    pub fn read(value: &'a Value) -> Option<Self> {
        Self::read_within(value, MAX_WRAPPERS)
    }

    fn read_within(value: &'a Value, left: usize) -> Option<Self> {
        let inner = || Self::read_within(value.get("ofType")?, left.checked_sub(1)?).map(Box::new);
        match value.get("kind")?.as_str()? {
            "NON_NULL" => inner().map(Self::NonNull),
            "LIST" => inner().map(Self::List),
            _ => name(value).map(Self::Named),
        }
    }

    /// The named type inside its wrappers.
    pub fn named(&self) -> &'a str {
        match self {
            Self::Named(name) => name,
            Self::List(inner) | Self::NonNull(inner) => inner.named(),
        }
    }

    /// Whether it is non-null.
    pub const fn required(&self) -> bool {
        matches!(self, Self::NonNull(_))
    }

    /// The type as GraphQL writes it (`[Role!]!`).
    pub fn text(&self) -> String {
        match self {
            Self::Named(name) => (*name).to_owned(),
            Self::List(inner) => format!("[{}]", inner.text()),
            Self::NonNull(inner) => format!("{}!", inner.text()),
        }
    }
}

/// The name of `value`, a type, field, argument or enum value; `None` for one that is not a
/// GraphQL name, so the documents a draft writes hold only names and punctuation.
pub fn name(value: &Value) -> Option<&str> {
    value.get("name")?.as_str().filter(|name| is_name(name))
}

/// Whether `text` is a GraphQL name: `[_A-Za-z][_0-9A-Za-z]*`.
fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// An argument: its name, its type, and whether it has a default.
pub type Arg<'a> = (&'a str, Ty<'a>, bool);

/// The arguments of `field`, each with its type and whether it has a default. One whose name or
/// type cannot be read is left out when it may be (it has a default, or its type is nullable);
/// `None` when one that may be required cannot be read, so the field cannot be called.
pub fn args(field: &Value) -> Option<Vec<Arg<'_>>> {
    let args = field.get("args").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut read = Vec::new();
    for arg in args {
        let defaulted = arg.get("defaultValue").is_some_and(|value| !value.is_null());
        match (name(arg), arg.get("type").and_then(Ty::read)) {
            (Some(name), Some(ty)) => read.push((name, ty, defaulted)),
            (_, ty) if defaulted || ty.as_ref().is_some_and(|ty| !ty.required()) => {}
            _ => return None,
        }
    }
    Some(read)
}
