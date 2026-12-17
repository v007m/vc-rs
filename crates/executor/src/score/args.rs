//! BFCL's argument rules (D1201), which `toolCalls` and `trajectory` share: each parameter the
//! expected call names lists the values it accepts, a scalar standing for a one-item list and
//! `""` letting the parameter be left out; a parameter the call sends that is not named fails.

use serde_json::{Map, Number, Value};

/// The characters BFCL's standardisation drops from a string before comparing, besides whitespace.
const DROPPED: [char; 7] = [',', '.', '/', '-', '_', '*', '^'];

/// Why `sent` does not meet `expected`, naming the parameter but never its value; `None` when it
/// does.
pub fn unmet(expected: &Map<String, Value>, sent: &Map<String, Value>) -> Option<String> {
    for (name, value) in sent {
        let Some(accepted) = expected.get(name) else {
            return Some(format!("`{name}` is not an expected argument"));
        };
        if !listed(accepted).iter().any(|one| same(value, one)) {
            return Some(format!("`{name}` is none of its accepted values"));
        }
    }
    let missing = expected.iter().find(|(name, accepted)| !sent.contains_key(*name) && !optional(accepted));
    missing.map(|(name, _)| format!("`{name}` is missing"))
}

/// The values a parameter accepts: a list's items, or the one value.
fn listed(accepted: &Value) -> &[Value] {
    match accepted {
        Value::Array(values) => values,
        one => std::slice::from_ref(one),
    }
}

/// Whether `""` is among the accepted values, so the parameter may be left out.
fn optional(accepted: &Value) -> bool {
    listed(accepted).iter().any(|value| value.as_str() == Some(""))
}

/// Whether a sent value is an accepted one: strings standardised, an int for a float, lists in
/// order, maps by the same rules as the arguments.
fn same(sent: &Value, accepted: &Value) -> bool {
    match (sent, accepted) {
        (Value::String(sent), Value::String(accepted)) => standard(sent) == standard(accepted),
        (Value::Number(sent), Value::Number(accepted)) => numbers(sent, accepted),
        (Value::Array(sent), Value::Array(accepted)) => {
            sent.len() == accepted.len() && sent.iter().zip(accepted).all(|(sent, accepted)| same(sent, accepted))
        }
        (Value::Object(sent), Value::Object(accepted)) => unmet(accepted, sent).is_none(),
        (sent, accepted) => sent == accepted,
    }
}

/// An accepted int takes only an equal int; an accepted float takes any equal number, so `3`
/// is accepted for `3.0` but `3.0` is not for `3`, as BFCL's type check says.
fn numbers(sent: &Number, accepted: &Number) -> bool {
    if accepted.is_f64() { sent.as_f64() == accepted.as_f64() } else { !sent.is_f64() && sent == accepted }
}

/// `text` as BFCL standardises it: lowercased, without whitespace or `,./-_*^`, and `'` as `"`.
fn standard(text: &str) -> String {
    let kept = text.chars().filter(|c| !c.is_whitespace() && !DROPPED.contains(c));
    kept.flat_map(char::to_lowercase).map(|c| if c == '\'' { '"' } else { c }).collect()
}

#[cfg(test)]
#[path = "args_tests.rs"]
mod tests;
