//! The zero-value body of a message (D790): every field under its proto3 JSON name, at the
//! value a server reads when the field is not sent, so an author fills in what the call needs.

use prost_reflect::{Cardinality, FieldDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value, json};

/// The package of the well-known types, whose JSON forms are not plain messages.
const WELL_KNOWN: &str = "google.protobuf.";

/// `message` as a JSON object of zero values: `""` for strings and bytes, `0` for numbers
/// (`"0"` for 64-bit integers, as proto3 JSON writes them), `false`, an enum's first value,
/// `[]` and `{}` for repeated fields and maps, and a nested message the same way. A message
/// already being written (a recursive type) is `{}`. Members of a real `oneof` and fields of a
/// well-known type are left out: the author picks one, or writes the type's JSON form.
pub fn skeleton(message: &MessageDescriptor) -> Value {
    written(message, &mut Vec::new())
}

fn written(message: &MessageDescriptor, open: &mut Vec<String>) -> Value {
    if open.iter().any(|name| name == message.full_name()) {
        return Value::Object(Map::new());
    }
    open.push(message.full_name().to_owned());
    let fields = message.fields().filter(shown);
    let object = fields.map(|field| (field.json_name().to_owned(), zero(&field, open))).collect();
    open.pop();
    Value::Object(object)
}

/// Whether `field` is in the skeleton.
fn shown(field: &FieldDescriptor) -> bool {
    let chosen = field.containing_oneof().is_some_and(|oneof| !oneof.is_synthetic());
    let known = matches!(field.kind(), Kind::Message(nested) if nested.full_name().starts_with(WELL_KNOWN));
    !chosen && !known
}

fn zero(field: &FieldDescriptor, open: &mut Vec<String>) -> Value {
    if field.is_map() {
        return json!({});
    }
    if field.cardinality() == Cardinality::Repeated {
        return json!([]);
    }
    match field.kind() {
        Kind::Message(nested) => written(&nested, open),
        Kind::Enum(named) => named.values().next().map_or(Value::Null, |value| json!(value.name())),
        kind => scalar(&kind),
    }
}

fn scalar(kind: &Kind) -> Value {
    match kind {
        Kind::String | Kind::Bytes => json!(""),
        Kind::Bool => json!(false),
        Kind::Int64 | Kind::Sint64 | Kind::Sfixed64 | Kind::Uint64 | Kind::Fixed64 => json!("0"),
        _ => json!(0),
    }
}

#[cfg(test)]
#[path = "skeleton_tests.rs"]
mod tests;
