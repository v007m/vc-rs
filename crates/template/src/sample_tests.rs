use std::cell::Cell;

use indexmap::IndexMap;
use serde_json::{Map, Value, json};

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

/// `levels` of `wrap` around `inner`, the innermost first.
fn nest(levels: usize, inner: Value, wrap: impl Fn(Value) -> Value) -> Value {
    (0..levels).fold(inner, |value, _| wrap(value))
}

fn object_of(inner: Value) -> Value {
    let properties: Map<String, Value> = std::iter::once(("a".to_owned(), inner)).collect();
    json!({"type": "object", "properties": properties})
}

#[test]
fn nesting_is_cut_short_below_max_depth_and_each_level_counts_once() {
    let end = json!({"const": "end"});
    let depth = usize::from(super::MAX_DEPTH);
    let deep = |wrap: fn(Value) -> Value| sample(&nest(12, end.clone(), wrap), 1);
    assert_eq!(deep(object_of), nest(depth + 1, Value::Null, |value| json!({"a": value})));
    let array = |items| json!({"type": "array", "items": items});
    assert_eq!(deep(array), nest(depth, json!([null]), |value| json!([value])));
    let one_of = |inner| json!({"oneOf": [object_of(inner)]});
    let all_of = |inner| json!({"allOf": [object_of(inner)]});
    let every_other = nest(depth / 2, Value::Null, |value| json!({"a": value}));
    assert_eq!(deep(one_of), every_other);
    assert_eq!(deep(all_of), every_other);
}

#[test]
fn a_ref_counts_one_level_so_a_loop_stops_after_four_nodes() {
    let schema = json!({"$defs": {"node": object_of(json!({"$ref": "#/$defs/node"}))}, "$ref": "#/$defs/node"});
    assert_eq!(sample(&schema, 1), nest(4, Value::Null, |value| json!({"a": value})));
}

#[test]
fn all_of_merges_objects_and_takes_a_value_only_when_it_comes_first() {
    let first = json!({"allOf": [{"const": 3}, {"type": "object", "properties": {"x": {"const": 1}}}]});
    assert_eq!(sample(&first, 1), json!(3));
    let later = json!({"allOf": [{"type": "object", "properties": {"x": {"const": 1}}}, {"const": 3}]});
    assert_eq!(sample(&later, 1), json!({"x": 1}));
}

#[test]
fn a_schema_without_a_type_is_known_by_its_keys() {
    assert_eq!(sample(&json!({"description": "anything"}), 1), Value::Null);
    assert_eq!(sample(&json!({"properties": {"a": {"const": 1}}}), 1), json!({"a": 1}));
    assert_eq!(sample(&json!({"items": {"const": 1}}), 1), json!([1]));
    assert_eq!(sample(&json!({"minimum": 2, "maximum": 2}), 1), json!(2.0));
}

#[test]
fn numbers_and_booleans_draw_exact_values_from_the_seed() {
    let number = sample(&json!({"type": "number"}), 4);
    assert_eq!(number, json!(458.21), "within 0 to 1000");
    let above = sample(&json!({"type": "number", "minimum": 2}), 4);
    assert_eq!(above, json!(460.21), "within 2 to 1002");
    let flags: Vec<Value> = (1..=4).map(|seed| sample(&json!({"type": "boolean"}), seed)).collect();
    assert_eq!(flags, [json!(true), json!(false), json!(true), json!(false)]);
}

#[test]
fn date_hostname_and_ipv4_formats_draw_strings_of_their_shape() {
    let draw = |format: &str| sample(&json!({"type": "string", "format": format}), 6);
    let date = draw("date");
    let shaped = |text: &str| {
        let dash = |at: usize, char: u8| if at == 4 || at == 7 { char == b'-' } else { char.is_ascii_digit() };
        text.len() == 10 && text.bytes().enumerate().all(|(at, char)| dash(at, char))
    };
    assert!(date.as_str().is_some_and(shaped), "{date}");
    let host = draw("hostname");
    let label = host.as_str().and_then(|host| host.strip_suffix(".example.com")).unwrap_or_default();
    assert!(!label.is_empty() && !label.contains('.'), "{host}");
    let ip = draw("ipv4");
    let last = ip.as_str().and_then(|ip| ip.strip_prefix("192.0.2.")).and_then(|last| last.parse::<u16>().ok());
    assert!(last.is_some_and(|last| (1..=254).contains(&last)), "{ip}");
}
