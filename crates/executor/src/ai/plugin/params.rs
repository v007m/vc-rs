//! What a format plugin is sent (D1433, D1434): a 2xx response's status, headers and body, nothing
//! else. The run's hidden headers read `••••`, and a response holding a value the run hides
//! (a secret, a credential or a hidden value) is never sent: it fails closed with V5142.

use serde_json::{Map, Value, json};
use vc_diagnostics::Code;
use vc_interfaces::{CALL_DEADLINE, PLUGIN_PARAMS_CAP};
use vc_model::Failure;

use crate::{MASKED, Redactor};

/// The method a format plugin reads an answer with.
pub const METHOD: &str = "format/read";

/// The `response` a format plugin is sent for `root`, a response root: its `status`,
/// `headers` (each the run hides as `••••`) and `body`, as `response.body` binds it.
///
/// # Errors
///
/// V5142, naming `plugin`, when any key, text or number in it holds a value the run masks;
/// nothing is sent then, whatever the lock grants.
pub fn response(root: &Value, (plugin, redactor): (&str, &Redactor)) -> Result<Value, Failure> {
    let response = json!({
        "status": root["status"],
        "headers": headers(&root["headers"], redactor),
        "body": root["body"],
    });
    if holds_hidden(&response, redactor) {
        let message = format!(
            "the response holds a value the run masks (a secret, credential or hidden value); format plugin \
             `{plugin}` is never sent one"
        );
        return Err(Failure::new(message).with_code(Code::V5142.to_string()));
    }
    Ok(response)
}

/// The `format/read` params reading `response` in the format `format`.
///
/// # Errors
///
/// V5143 when they are over the plugin message cap, so they are not sent.
pub fn sent(format: &str, response: &Value) -> Result<Value, Failure> {
    let timeout = u64::try_from(CALL_DEADLINE.as_millis()).unwrap_or(u64::MAX);
    let params = json!({"format": format, "response": response, "timeoutMs": timeout});
    let size = params.to_string().len();
    if size > PLUGIN_PARAMS_CAP {
        let message =
            format!("the response is {size} bytes as sent; a format plugin is sent at most 16 MiB less 64 KiB");
        return Err(Failure::new(message).with_code(Code::V5143.to_string()));
    }
    Ok(params)
}

/// `headers` with each one the run hides (`Authorization`, `Cookie`, `redact.headers`) as `••••`.
fn headers(headers: &Value, redactor: &Redactor) -> Value {
    let Some(headers) = headers.as_object() else { return Value::Object(Map::new()) };
    let shown = |(name, value): (&String, &Value)| {
        let value = if redactor.hides_header(name) { Value::String(MASKED.to_owned()) } else { value.clone() };
        (name.clone(), value)
    };
    Value::Object(headers.iter().map(shown).collect())
}

/// Whether a key, text or number anywhere in `value` holds a value the run masks.
fn holds_hidden(value: &Value, redactor: &Redactor) -> bool {
    let masks = |text: &str| redactor.text(text) != text;
    match value {
        Value::String(text) => masks(text),
        Value::Number(number) => masks(&number.to_string()),
        Value::Array(items) => items.iter().any(|item| holds_hidden(item, redactor)),
        Value::Object(map) => map.iter().any(|(key, item)| masks(key) || holds_hidden(item, redactor)),
        Value::Bool(_) | Value::Null => false,
    }
}

#[cfg(test)]
#[path = "params_tests.rs"]
mod tests;
