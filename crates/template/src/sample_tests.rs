use std::cell::Cell;

use indexmap::IndexMap;
use serde_json::{Value, json};

use super::{sample_of_name, sample_of_schema};
use crate::{Chance, FakeCx, compile_schema};

struct Counting(Cell<u64>);

impl Chance for Counting {
    fn next_u64(&self) -> u64 {
        let next = self.0.get().wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0.set(next);
        next
    }
}

fn sample(schema: &Value, seed: u64) -> Value {
    let chance = Counting(Cell::new(seed));
    sample_of_schema(schema, schema, &FakeCx::new(&chance, 1_780_000_000_000))
}

fn fits(schema: &Value, value: &Value) -> Vec<String> {
    let schemas: IndexMap<String, Value> = std::iter::once(("s".to_owned(), schema.clone())).collect();
    compile_schema(&schemas, "s").map_or_else(|error| vec![error.to_string()], |validator| validator.breaks(value))
}

#[test]
fn a_sample_fits_its_schema_and_the_same_seed_repeats_it() {
    let schema = json!({
        "type": "object",
        "required": ["id", "email", "age", "tags", "active", "price", "joined", "home", "code"],
        "properties": {
            "id": {"type": "string", "format": "uuid"},
            "email": {"type": "string", "format": "email"},
            "age": {"type": "integer", "minimum": 18, "maximum": 99},
            "tags": {"type": "array", "items": {"type": "string"}, "minItems": 2},
            "active": {"type": "boolean"},
            "price": {"type": "number", "minimum": 1, "maximum": 5},
            "joined": {"type": "string", "format": "date-time"},
            "home": {"type": "string", "format": "uri"},
            "code": {"type": "string", "pattern": "^[A-Z]{3}-[0-9]{2}$"}
        }
    });
    let value = sample(&schema, 7);
    assert_eq!(fits(&schema, &value), Vec::<String>::new(), "{value}");
    assert_eq!(value, sample(&schema, 7));
    assert_ne!(value, sample(&schema, 8));
    assert_eq!(value.get("tags").and_then(Value::as_array).map(Vec::len), Some(2));
}

#[test]
fn an_example_const_default_or_enum_is_taken_as_it_is() {
    let schema = json!({"type": "object", "properties": {
        "a": {"type": "string", "example": "given"},
        "b": {"const": 3},
        "c": {"type": "string", "default": "plain"},
        "d": {"type": "string", "enum": ["open", "closed"]}
    }});
    assert_eq!(sample(&schema, 1), json!({"a": "given", "b": 3, "c": "plain", "d": "open"}));
}

#[test]
fn refs_all_of_one_of_and_nullable_types_are_followed() {
    let schema = json!({
        "$defs": {"user": {"type": "object", "required": ["name"], "properties": {"name": {"type": "string"}}}},
        "type": "object",
        "required": ["owner", "both", "either", "maybe"],
        "properties": {
            "owner": {"$ref": "#/$defs/user"},
            "both": {"allOf": [{"$ref": "#/$defs/user"}, {"type": "object", "properties": {"age": {"type": "integer"}}}]},
            "either": {"oneOf": [{"type": "integer"}, {"type": "string"}]},
            "maybe": {"type": ["null", "boolean"]}
        }
    });
    let value = sample(&schema, 3);
    assert_eq!(fits(&schema, &value), Vec::<String>::new(), "{value}");
    assert!(value.pointer("/both/age").is_some_and(Value::is_i64));
    assert!(value.pointer("/maybe").is_some_and(Value::is_boolean));
}

#[test]
fn a_ref_that_loops_is_cut_short_and_a_missing_one_is_null() {
    let schema = json!({"$defs": {"node": {"type": "object", "properties": {"next": {"$ref": "#/$defs/node"}}}},
        "type": "object", "properties": {"head": {"$ref": "#/$defs/node"}, "gone": {"$ref": "#/$defs/none"}}});
    let value = sample(&schema, 1);
    assert_eq!(value.get("gone"), Some(&Value::Null));
    assert!(value.to_string().matches("next").count() <= usize::from(super::MAX_DEPTH));
}

#[test]
fn a_string_field_without_a_format_is_named_by_its_field() {
    let chance = Counting(Cell::new(5));
    let cx = FakeCx::new(&chance, 1_780_000_000_000);
    let email = sample_of_name("contactEmail", &cx).and_then(|value| value.as_str().map(str::to_owned));
    assert!(email.is_some_and(|email| email.contains('@')));
    let id = sample_of_name("userId", &cx).and_then(|value| value.as_str().map(str::to_owned));
    assert_eq!(id.map(|id| id.len()), Some(36));
    assert!(sample_of_name("url", &cx).is_some_and(|url| url.as_str().is_some_and(|url| url.starts_with("https://"))));
    assert_eq!(sample_of_name("colour", &cx), None);
    let schema = json!({"type": "object", "properties": {"email": {"type": "string"}}});
    assert!(sample(&schema, 2).pointer("/email").and_then(Value::as_str).is_some_and(|email| email.contains('@')));
}
