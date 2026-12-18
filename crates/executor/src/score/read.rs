//! How the scorers read `of` and their rendered keys: text as text, and a number or a bool as its
//! JSON text, so a value from an example row's text column reads as the same value written.

use serde_json::{Map, Value};

/// `of` as text; a number or a bool as its JSON text.
///
/// # Errors
///
/// A null, a list or a map: a text scorer reads text.
pub fn text(of: &Value) -> Result<String, String> {
    scalar(of).ok_or_else(|| format!("`of` is {}; a text scorer reads text", kind(of)))
}

/// `key`'s texts: one, or a non-empty list of them.
///
/// # Errors
///
/// When `key` is missing, empty, or holds anything but text, numbers and bools.
pub fn texts(config: &Map<String, Value>, key: &str) -> Result<Vec<String>, String> {
    let wrong = |value: &Value| format!("`{key}` is {}; it takes text or a list of text", kind(value));
    match config.get(key) {
        None => Err(format!("`{key}` is missing")),
        Some(Value::Array(items)) if items.is_empty() => Err(format!("`{key}` is an empty list")),
        Some(Value::Array(items)) => items.iter().map(|item| scalar(item).ok_or_else(|| wrong(item))).collect(),
        Some(value) => scalar(value).map(|text| vec![text]).ok_or_else(|| wrong(value)),
    }
}

/// `key` as a number, or numeric text; `default` when it is missing.
///
/// # Errors
///
/// When it is missing with no default, or is not a finite number.
pub fn number(config: &Map<String, Value>, key: &str, default: Option<f64>) -> Result<f64, String> {
    let read = match config.get(key) {
        None => return default.ok_or_else(|| format!("`{key}` is missing")),
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        Some(_) => None,
    };
    read.filter(|number| number.is_finite()).ok_or_else(|| format!("`{key}` is not a number"))
}

/// `key` as a bool, or `true` or `false` as text; `default` when it is missing.
///
/// # Errors
///
/// When it is anything else.
pub fn flag(config: &Map<String, Value>, key: &str, default: bool) -> Result<bool, String> {
    match config.get(key) {
        None => Ok(default),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(Value::String(text)) => text.parse().map_err(|_| format!("`{key}` is not true or false")),
        Some(_) => Err(format!("`{key}` is not true or false")),
    }
}

/// `key` as one word; `default` when it is missing.
///
/// # Errors
///
/// When it is not text.
pub fn word<'c>(config: &'c Map<String, Value>, key: &str, default: &'c str) -> Result<&'c str, String> {
    match config.get(key) {
        None => Ok(default),
        Some(Value::String(word)) => Ok(word),
        Some(other) => Err(format!("`{key}` is {}; it takes a word", kind(other))),
    }
}

/// `values` quoted as a reason shows what was expected: `"Paris"`, or `one of ["Paris","paris"]`.
pub fn quoted(values: &[String]) -> String {
    match values {
        [one] => Value::from(one.as_str()).to_string(),
        many => format!("one of {}", Value::from(many.to_vec())),
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// What `value` is, as a message names it: `a list`, `text`.
pub const fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Array(_) => "a list",
        Value::Object(_) => "a map",
        Value::Bool(_) => "a bool",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
    }
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
