//! V2320: the literal parts of a `grpc` api's `body` against the rpc's input message, read as
//! the proto3 JSON mapping reads them. A field is named by its JSON name or its proto name; a
//! templated value, a `$`-key and a well-known type are left to the run.

use prost_reflect::{FieldDescriptor, Kind, MessageDescriptor};
use vc_diagnostics::{Code, Diagnostic};
use vc_parser::{Entry, Node, ScalarKind, Value};

use crate::suggest::{self, Misspelling};

/// The package of the well-known types, whose JSON forms are not their fields (a `Timestamp` is
/// text, a `Struct` any map).
const WELL_KNOWN: &str = "google.protobuf.";

/// Every V2320 in `body`, the request of an rpc that takes `message`.
pub fn check(body: &Node, message: &MessageDescriptor) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    fields(body, message, &mut found);
    found
}

/// The fields of the map `node` against `message`; a node that is not a map is V2320.
fn fields(node: &Node, message: &MessageDescriptor, found: &mut Vec<Diagnostic>) {
    if templated(node) {
        return;
    }
    let Value::Map(entries) = &node.value else {
        found.push(unfit(node, &format!("a `{}` message, a map of its fields", message.full_name())));
        return;
    };
    for entry in entries {
        match field(message, &entry.key) {
            Some(field) => value(&entry.value, &field, found),
            None => found.push(unknown(entry, message)),
        }
    }
}

/// The field `key` names, by its JSON name or its proto name.
fn field(message: &MessageDescriptor, key: &str) -> Option<FieldDescriptor> {
    message.get_field_by_json_name(key).or_else(|| message.get_field_by_name(key))
}

/// The value of `field`: a list for a repeated field, a map for a map field.
fn value(node: &Node, field: &FieldDescriptor, found: &mut Vec<Diagnostic>) {
    if templated(node) || is_null(node) {
        return;
    }
    if field.is_map() {
        let Value::Map(entries) = &node.value else { return found.push(unfit(node, "a map")) };
        let Kind::Message(entry) = field.kind() else { return };
        let values = entry.map_entry_value_field().kind();
        return entries.iter().for_each(|entry| one(&entry.value, &values, found));
    }
    if field.is_list() {
        let Value::Seq(items) = &node.value else { return found.push(unfit(node, "a list")) };
        return items.iter().for_each(|item| one(item, &field.kind(), found));
    }
    one(node, &field.kind(), found);
}

/// One value of `kind`.
fn one(node: &Node, kind: &Kind, found: &mut Vec<Diagnostic>) {
    if templated(node) || is_null(node) {
        return;
    }
    match kind {
        Kind::Message(message) if !message.full_name().starts_with(WELL_KNOWN) => fields(node, message, found),
        Kind::Message(_) => {}
        kind => found.extend(scalar(node, kind)),
    }
}

/// V2320 when the scalar `node` is not a JSON form of `kind`.
fn scalar(node: &Node, kind: &Kind) -> Option<Diagnostic> {
    let written = node.as_scalar().map(|scalar| scalar.kind);
    let (fits, wanted) = match kind {
        Kind::Bool => (written == Some(ScalarKind::Bool), "a boolean"),
        Kind::String | Kind::Bytes => (written.is_some_and(|kind| kind != ScalarKind::Null), "text"),
        Kind::Float | Kind::Double => (number(node, written, Some(ScalarKind::Float)), "a number"),
        Kind::Enum(values) => return named_value(node, values),
        _ => (number(node, written, None), "a whole number"),
    };
    (!fits).then(|| unfit(node, wanted))
}

/// Whether `node` is a whole number, or `also` (a fraction), or text the proto3 JSON mapping
/// reads as one: digits, or `NaN` and `Infinity` for a fraction.
fn number(node: &Node, written: Option<ScalarKind>, also: Option<ScalarKind>) -> bool {
    let fraction = also.is_some();
    match written {
        Some(ScalarKind::Int) => true,
        Some(kind) if Some(kind) == also => true,
        Some(ScalarKind::String) => node.as_scalar().is_some_and(|scalar| numeric(&scalar.text, fraction)),
        _ => false,
    }
}

/// Whether `text` is a number as the proto3 JSON mapping reads one from a string.
fn numeric(text: &str, fraction: bool) -> bool {
    if !fraction {
        return text.parse::<i128>().is_ok();
    }
    matches!(text, "NaN" | "Infinity" | "-Infinity") || text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// V2320 when an enum value is written as text that names none of `values`.
fn named_value(node: &Node, values: &prost_reflect::EnumDescriptor) -> Option<Diagnostic> {
    let scalar = node.as_scalar()?;
    match scalar.kind {
        ScalarKind::Int => None,
        ScalarKind::String if values.get_value_by_name(&scalar.text).is_some() => None,
        _ => {
            let names: Vec<String> = values.values().map(|value| value.name().to_owned()).collect();
            let known: Vec<&str> = names.iter().map(String::as_str).collect();
            let diagnostic = unfit(node, &format!("a value of `{}`", values.full_name()));
            let misspelling = Misspelling { word: &scalar.text, span: node.span, known: &known };
            Some(suggest::hint(diagnostic, &misspelling))
        }
    }
}

/// V2320 for a key that names no field of `message`, with the close field names.
fn unknown(entry: &Entry, message: &MessageDescriptor) -> Diagnostic {
    let names: Vec<String> = message.fields().map(|field| field.json_name().to_owned()).collect();
    let known: Vec<&str> = names.iter().map(String::as_str).collect();
    let text = format!("`{}` is not a field of `{}`", entry.key, message.full_name());
    let diagnostic = Diagnostic::new(Code::V2320, entry.key_span, text).label("no such field");
    let diagnostic = diagnostic.note(format!("its fields: {}", suggest::quoted(&known)));
    suggest::hint(diagnostic, &Misspelling { word: &entry.key, span: entry.key_span, known: &known })
}

/// V2320 for a value that is not `wanted`.
fn unfit(node: &Node, wanted: &str) -> Diagnostic {
    let text = format!("this value is {}, where the message takes {wanted}", written(node));
    Diagnostic::new(Code::V2320, node.span, text).label(format!("{wanted} expected"))
}

/// A value written with a template, or a map of `$` keys (`$file`, `$extend`), which the run fills.
fn templated(node: &Node) -> bool {
    match &node.value {
        Value::Scalar(scalar) => scalar.text.contains("${"),
        Value::Map(entries) => entries.iter().any(|entry| entry.key.starts_with('$')),
        Value::Seq(_) => false,
    }
}

/// What `node` is, in words.
fn written(node: &Node) -> &'static str {
    match node.as_scalar().map(|scalar| scalar.kind) {
        None => node.kind_name(),
        Some(ScalarKind::Bool) => "a boolean",
        Some(ScalarKind::Int) => "a whole number",
        Some(ScalarKind::Float) => "a number",
        Some(ScalarKind::Null | ScalarKind::String) => "text",
    }
}

fn is_null(node: &Node) -> bool {
    node.as_scalar().is_some_and(|scalar| scalar.kind == ScalarKind::Null)
}

#[cfg(test)]
#[path = "grpc_body_tests.rs"]
mod tests;
