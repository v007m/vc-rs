//! What a plugin call sends and gets back (D1166): the check that the envelope holds no secret
//! the plugin is not granted (D1164), and the `executor/send` answer read as a response.

use std::collections::BTreeSet;

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use serde_json::{Map, Value};
use vc_interfaces::{Secrets, TransportError};
use vc_model::{HttpResponse, Size};

/// A secret value shorter than this is not looked for, as the redactor does not mask one either:
/// it would match too much of any request.
const SHORTEST: usize = 4;

/// Refuses `envelope` when it holds the value of a run secret `plugin` is not granted (V5142),
/// naming the secret and never its value. A value one of its granted secrets has too is the
/// plugin's to see.
pub fn granted(envelope: &Value, (plugin, grants): (&str, &[String]), secrets: &Secrets) -> Result<(), TransportError> {
    let is_granted = |name: &str| grants.iter().any(|grant| grant == name);
    let allowed: BTreeSet<&str> =
        secrets.iter().filter(|(name, _)| is_granted(name)).map(|(_, secret)| secret.expose()).collect();
    let refused = secrets.iter().filter(|(name, _)| !is_granted(name)).find(|(_, secret)| {
        let value = secret.expose();
        value.chars().count() >= SHORTEST && !allowed.contains(value) && holds(envelope, value)
    });
    refused.map_or(Ok(()), |(secret, _)| {
        Err(TransportError::Ungranted { plugin: plugin.to_owned(), secret: secret.to_owned() })
    })
}

/// Whether `value` appears in any key or text of `json`, numbers and booleans written out.
fn holds(json: &Value, value: &str) -> bool {
    match json {
        Value::String(text) => text.contains(value),
        Value::Array(items) => items.iter().any(|item| holds(item, value)),
        Value::Object(map) => map.iter().any(|(key, item)| key.contains(value) || holds(item, value)),
        Value::Number(_) | Value::Bool(_) => json.to_string().contains(value),
        Value::Null => false,
    }
}

/// `answer` as a response: `status` a whole number from 100 to 999 (200 when absent), `headers`
/// an object of text, `body` any JSON (a string is a text body). Anything else is V5141.
pub fn response(plugin: &str, answer: Value, limit: Size) -> Result<HttpResponse, TransportError> {
    let shapeless =
        |reason: &str| TransportError::NotAResponse { plugin: plugin.to_owned(), reason: reason.to_owned() };
    let Value::Object(mut answer) = answer else { return Err(shapeless("it is not an object")) };
    let status =
        status(answer.get("status")).ok_or_else(|| shapeless("`status` is not a whole number from 100 to 999"))?;
    let headers = headers(answer.get("headers")).map_err(|reason| shapeless(&reason))?;
    let body = body(answer.remove("body"));
    let wire_size = u64::try_from(body.len()).unwrap_or(u64::MAX);
    if wire_size > limit.bytes() {
        return Err(TransportError::BodyTooLarge { limit });
    }
    Ok(HttpResponse { status, headers, body, wire_size, trailers: HeaderMap::new() })
}

fn status(written: Option<&Value>) -> Option<StatusCode> {
    match written {
        None | Some(Value::Null) => Some(StatusCode::OK),
        Some(value) => StatusCode::from_u16(u16::try_from(value.as_u64()?).ok()?).ok(),
    }
}

fn headers(written: Option<&Value>) -> Result<HeaderMap, String> {
    match written {
        None | Some(Value::Null) => Ok(HeaderMap::new()),
        Some(Value::Object(map)) => header_map(map),
        Some(_) => Err("`headers` is not an object".to_owned()),
    }
}

fn header_map(map: &Map<String, Value>) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    for (name, value) in map {
        let not_a_header = || format!("`headers.{name}` is not a header name with a text value");
        let name = HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes()).map_err(|_| not_a_header())?;
        let value = value.as_str().and_then(|text| HeaderValue::from_str(text).ok()).ok_or_else(not_a_header)?;
        headers.append(name, value);
    }
    Ok(headers)
}

fn body(written: Option<Value>) -> Bytes {
    match written {
        None | Some(Value::Null) => Bytes::new(),
        Some(Value::String(text)) => Bytes::from(text),
        Some(json) => Bytes::from(json.to_string()),
    }
}
