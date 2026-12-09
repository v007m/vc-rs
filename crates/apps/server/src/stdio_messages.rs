//! The JSON-RPC 2.0 messages of `vc sdk serve` (D1044): reading a request, the error codes and
//! answers, and the names and versions a client sends.

use serde_json::{Map, Value, json};

/// The JSON-RPC error codes the session answers with.
pub const PARSE_ERROR: i64 = -32_700;
pub const INVALID_REQUEST: i64 = -32_600;
pub const NO_SUCH_METHOD: i64 = -32_601;
pub const INVALID_PARAMS: i64 = -32_602;
pub const NOT_INITIALIZED: i64 = -32_002;
pub const BUSY: i64 = -32_001;
pub const ENGINE_ERROR: i64 = -32_000;

/// The longest method name or version named back in an error.
/// Why a message that is not a request was refused.
pub const NOT_A_REQUEST: &str = "a request needs `jsonrpc: \"2.0\"`, a `method` and an `id`";

const LONGEST_NAMED: usize = 64;

/// One message read: a request, a notification of the method it names, or the client's answer
/// to a request the server sent (`callback.invoke`, D1072).
pub enum Parsed {
    Request(Request),
    Notification(String),
    Response(Response),
}

/// The client's answer to the server's request `id`: its result, or its error's message.
pub struct Response {
    pub id: String,
    pub outcome: Result<Value, String>,
}

/// One request: its id, method and params.
pub struct Request {
    pub id: Value,
    pub method: String,
    pub params: Value,
}

/// Whether `message` carries a `result` or an `error`, as an answer does.
fn answers(message: &Map<String, Value>) -> bool {
    message.contains_key("result") || message.contains_key("error")
}

/// The answer `message` gives to request `id`: an error answer's message, or its result.
fn response(id: String, mut message: Map<String, Value>) -> Response {
    let threw = |error: Value| error.get("message").and_then(Value::as_str).unwrap_or("the callback failed").to_owned();
    let outcome = message
        .remove("error")
        .map_or_else(|| Ok(message.remove("result").unwrap_or(Value::Null)), |error| Err(threw(error)));
    Response { id, outcome }
}

/// The request in `body`, or the method of a notification, which is not answered; the error
/// answer for a body that is not a JSON-RPC 2.0 request.
pub fn parse(body: &[u8]) -> Result<Parsed, Value> {
    let Ok(message) = serde_json::from_slice::<Value>(body) else {
        return Err(failure(&Value::Null, PARSE_ERROR, "a message is not JSON"));
    };
    let Value::Object(mut message) = message else {
        return Err(failure(&Value::Null, INVALID_REQUEST, "a message must be a JSON-RPC 2.0 object"));
    };
    let shaped = message.get("jsonrpc").and_then(Value::as_str) == Some("2.0");
    let (id, method) = (message.remove("id"), message.remove("method"));
    let params = message.remove("params").unwrap_or(Value::Null);
    match (id, method) {
        (None, Some(Value::String(method))) if shaped => Ok(Parsed::Notification(method)),
        (Some(id @ (Value::String(_) | Value::Number(_))), Some(Value::String(method))) if shaped => {
            Ok(Parsed::Request(Request { id, method, params }))
        }
        (Some(Value::String(id)), None) if shaped && answers(&message) => Ok(Parsed::Response(response(id, message))),
        (id, _) => {
            let id = id.filter(|id| id.is_string() || id.is_number()).unwrap_or(Value::Null);
            Err(failure(&id, INVALID_REQUEST, NOT_A_REQUEST))
        }
    }
}

/// The service method `method` calls: `engine/compile` calls `Compile`.
pub fn rpc_name(method: &str) -> Option<String> {
    let name = method.strip_prefix("engine/")?;
    let mut letters = name.chars();
    let first = letters.next().filter(char::is_ascii_lowercase)?;
    letters
        .clone()
        .all(|letter| letter.is_ascii_alphanumeric())
        .then(|| format!("{}{}", first.to_ascii_uppercase(), letters.as_str()))
}

/// The major version of `version`, a version such as `1.0.0`: numbers and dots, then perhaps a
/// `-` or `+` suffix of letters, digits, dots, `-` and `+` (`1.0.0-rc.1`, `1.0.0+abc`).
pub fn major(version: &str) -> Option<u64> {
    let allowed = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '.' | '-' | '+');
    if version.len() > LONGEST_NAMED || !version.chars().all(allowed) {
        return None;
    }
    let core = version.split(['-', '+']).next()?;
    let numbers = core.split('.').all(|part| !part.is_empty() && part.bytes().all(|digit| digit.is_ascii_digit()));
    numbers.then(|| core.split('.').next()?.parse().ok()).flatten()
}

/// Why `method` is not served, naming it only when it is shaped like a method.
pub fn no_such_method(method: &str) -> String {
    if shaped_method(method) { format!("there is no method `{method}`") } else { "there is no such method".to_owned() }
}

/// Why the notification of `method` was not run, naming it only when it is shaped like a method.
pub fn not_a_request(method: &str) -> String {
    let named = if shaped_method(method) { format!("`{method}`") } else { "a method".to_owned() };
    format!("{named} came as a notification, with no `id`, and was not run: every method is a request")
}

/// Whether `method` is short and only letters, digits and `/`, so it can be named back.
pub fn shaped_method(method: &str) -> bool {
    method.len() <= LONGEST_NAMED && method.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '/')
}

/// The error answer to request `id`.
pub fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}
