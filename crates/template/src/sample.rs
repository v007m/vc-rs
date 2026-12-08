//! Values made from a shape, for `vc mock` (D995, D996): [`sample_of_schema`] turns a JSON
//! Schema into a value that fits it, drawn from the fake catalogue, so a seed repeats it.
//! Formats and field names pick a generator from a table, not a `match`.

use serde_json::{Map, Value};

use crate::fake_fns as run;
use crate::{FakeCx, FakeFn};

/// How deep `$ref`s and nesting are followed before a value is cut short with `null`.
pub const MAX_DEPTH: u8 = 8;

/// The most items a sampled array holds.
const MAX_ITEMS: u64 = 20;

/// The generator each string `format` takes.
const FORMATS: &[(&str, FakeFn)] = &[
    ("email", run::email),
    ("idn-email", run::email),
    ("uuid", run::uuid),
    ("date-time", run::recent),
    ("dateTime", run::recent),
    ("date", date),
    ("uri", uri),
    ("url", uri),
    ("hostname", hostname),
    ("ipv4", ipv4),
];

/// The generator a string field takes from its name when its schema names no format.
const NAMES: &[(&str, FakeFn)] = &[
    ("email", run::email),
    ("name", run::full_name),
    ("fullname", run::full_name),
    ("firstname", run::first_name),
    ("username", run::user_name),
    ("phone", run::phone),
    ("city", run::city),
    ("country", run::country),
    ("zip", run::zip_code),
    ("id", run::uuid),
    ("uuid", run::uuid),
    ("url", uri),
];

/// A value that fits `schema`, whose local `#/…` `$ref`s resolve in `root`.
///
/// An `example`, `const`, `default` or `enum` is taken as it is; otherwise each `type` draws
/// from `cx`. Every property of an object is filled, not only the required ones.
#[must_use]
pub fn sample_of_schema(schema: &Value, root: &Value, cx: &FakeCx<'_>) -> Value {
    Walk { root, cx }.value(schema, None, 0)
}

/// The generator a field takes from the end of its name, `camelCase` or `snake_case`.
const SUFFIXES: &[(&str, FakeFn)] = &[
    ("Id", run::uuid),
    ("_id", run::uuid),
    ("Email", run::email),
    ("_email", run::email),
    ("Url", uri),
    ("_url", uri),
];

/// A string for a field called `name`, by its name when the tables know it; `None` otherwise.
#[must_use]
pub fn sample_of_name(name: &str, cx: &FakeCx<'_>) -> Option<Value> {
    let key = name.to_ascii_lowercase().replace(['_', '-'], "");
    let named = NAMES.iter().find(|(hint, _)| *hint == key);
    let found = named.or_else(|| SUFFIXES.iter().find(|(suffix, _)| name.ends_with(suffix)));
    found.and_then(|(_, generate)| generate(&[], cx).ok())
}

struct Walk<'a> {
    root: &'a Value,
    cx: &'a FakeCx<'a>,
}

/// What a schema's `type` makes.
type Maker = fn(&Walk<'_>, &Value, Option<&str>, u8) -> Value;

/// The maker each `type` takes.
const TYPES: &[(&str, Maker)] = &[
    ("object", |walk, schema, field, depth| walk.object(schema, field, depth)),
    ("array", |walk, schema, field, depth| walk.array(schema, field, depth)),
    ("string", |walk, schema, field, depth| walk.string(schema, field, depth)),
    ("integer", |walk, schema, field, depth| walk.integer(schema, field, depth)),
    ("number", |walk, schema, field, depth| walk.number(schema, field, depth)),
    ("boolean", |walk, schema, field, depth| walk.boolean(schema, field, depth)),
];

impl Walk<'_> {
    fn value(&self, schema: &Value, field: Option<&str>, depth: u8) -> Value {
        if depth > MAX_DEPTH {
            return Value::Null;
        }
        if let Some(target) = schema.get("$ref").and_then(Value::as_str) {
            let found = target.strip_prefix('#').and_then(|pointer| self.root.pointer(pointer));
            return found.map_or(Value::Null, |found| self.value(found, field, depth + 1));
        }
        if let Some(given) = given(schema) {
            return given;
        }
        if let Some(first) = ["oneOf", "anyOf"].iter().find_map(|key| schema.get(*key)?.as_array()?.first()) {
            return self.value(first, field, depth + 1);
        }
        if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
            return self.all_of(parts, field, depth);
        }
        let kind = kind(schema);
        let maker = TYPES.iter().find(|(name, _)| Some(*name) == kind).map(|(_, maker)| *maker);
        maker.map_or(Value::Null, |maker| maker(self, schema, field, depth))
    }

    /// The objects of `parts` merged, a later key replacing an earlier one.
    fn all_of(&self, parts: &[Value], field: Option<&str>, depth: u8) -> Value {
        let mut merged = Map::new();
        for part in parts {
            match self.value(part, field, depth + 1) {
                Value::Object(map) => merged.extend(map),
                other if merged.is_empty() => return other,
                _ => {}
            }
        }
        Value::Object(merged)
    }

    fn object(&self, schema: &Value, _: Option<&str>, depth: u8) -> Value {
        let properties = schema.get("properties").and_then(Value::as_object);
        let filled = properties.into_iter().flatten();
        Value::Object(filled.map(|(name, inner)| (name.clone(), self.value(inner, Some(name), depth + 1))).collect())
    }

    fn array(&self, schema: &Value, field: Option<&str>, depth: u8) -> Value {
        let least = schema.get("minItems").and_then(Value::as_u64).unwrap_or(1).clamp(1, MAX_ITEMS);
        let items = schema.get("items").unwrap_or(&Value::Null);
        Value::Array((0..least).map(|_| self.value(items, field, depth + 1)).collect())
    }

    fn string(&self, schema: &Value, field: Option<&str>, _: u8) -> Value {
        let format = schema.get("format").and_then(Value::as_str);
        let by_format = FORMATS.iter().find(|(name, _)| Some(*name) == format).map(|(_, generate)| *generate);
        if let Some(value) = by_format.and_then(|generate| generate(&[], self.cx).ok()) {
            return value;
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str)
            && let Ok(value) = run::from_reg_exp(&[Value::from(pattern)], self.cx)
        {
            return value;
        }
        let named = field.and_then(|field| sample_of_name(field, self.cx));
        named.or_else(|| run::word(&[], self.cx).ok()).unwrap_or_else(|| Value::from("text"))
    }

    fn integer(&self, schema: &Value, _: Option<&str>, _: u8) -> Value {
        let low = schema.get("minimum").and_then(Value::as_i64).unwrap_or(1);
        let high = schema.get("maximum").and_then(Value::as_i64).unwrap_or_else(|| low.saturating_add(999));
        run::int(&[Value::from(low), Value::from(high.max(low))], self.cx).unwrap_or_else(|_| Value::from(low))
    }

    fn number(&self, schema: &Value, _: Option<&str>, _: u8) -> Value {
        let low = schema.get("minimum").and_then(Value::as_f64).unwrap_or(0.0);
        let high = schema.get("maximum").and_then(Value::as_f64).unwrap_or(low + 1000.0);
        run::price(&[Value::from(low), Value::from(high.max(low))], self.cx).unwrap_or_else(|_| Value::from(low))
    }

    fn boolean(&self, _: &Value, _: Option<&str>, _: u8) -> Value {
        Value::Bool(self.cx.chance.below(2) == 0)
    }
}

/// The value a schema gives outright: its `example`, `const`, `default` or first `enum` value.
fn given(schema: &Value) -> Option<Value> {
    let first = |key: &str| schema.get(key).and_then(Value::as_array).and_then(|list| list.first()).cloned();
    ["example", "const", "default"].iter().find_map(|key| schema.get(*key).cloned()).or_else(|| first("enum"))
}

/// The schema's `type` (the first that is not `null` in a list), else what its keys imply.
fn kind(schema: &Value) -> Option<&str> {
    match schema.get("type") {
        Some(Value::String(kind)) => Some(kind.as_str()),
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).find(|kind| *kind != "null"),
        _ if schema.get("properties").is_some() => Some("object"),
        _ if schema.get("items").is_some() => Some("array"),
        _ if schema.get("minimum").or_else(|| schema.get("maximum")).is_some() => Some("number"),
        _ => None,
    }
}

/// A calendar date: the first ten characters of a recent instant.
fn date(_: &[Value], cx: &FakeCx<'_>) -> Result<Value, String> {
    let instant = run::recent(&[], cx)?;
    Ok(Value::from(instant.as_str().and_then(|text| text.get(..10)).unwrap_or("2026-01-01")))
}

/// An `https` URL at a reserved example domain.
fn uri(_: &[Value], cx: &FakeCx<'_>) -> Result<Value, String> {
    let word = run::word(&[], cx)?;
    Ok(Value::from(format!("https://example.com/{}", word.as_str().unwrap_or("page"))))
}

/// A host name at a reserved example domain.
fn hostname(_: &[Value], cx: &FakeCx<'_>) -> Result<Value, String> {
    let word = run::word(&[], cx)?;
    Ok(Value::from(format!("{}.example.com", word.as_str().unwrap_or("host"))))
}

/// An `IPv4` address in the documentation range `192.0.2.0/24`.
#[expect(clippy::unnecessary_wraps, reason = "every generator has the `FakeFn` signature")]
fn ipv4(_: &[Value], cx: &FakeCx<'_>) -> Result<Value, String> {
    Ok(Value::from(format!("192.0.2.{}", 1 + cx.chance.below(254))))
}

#[cfg(test)]
#[path = "sample_tests.rs"]
mod tests;
