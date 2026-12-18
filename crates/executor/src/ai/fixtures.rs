//! Reading the recorded answers in `tests/fixtures/ai`.

use serde_json::{Map, Value};

use super::{AiMark, AiMismatch};

/// The JSON of a fixture's text.
pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// A recorded stream's messages, each its fields.
pub fn messages(stream: &Value) -> Vec<&Map<String, Value>> {
    stream.as_array().unwrap().iter().map(|message| message.as_object().unwrap()).collect()
}

/// `n` marks of `mark`.
pub fn marks(n: usize, mark: AiMark) -> Vec<AiMark> {
    vec![mark; n]
}

/// The mismatch's path and its provider message.
pub fn at(mismatch: AiMismatch) -> (String, Option<String>) {
    (mismatch.path, mismatch.message)
}
