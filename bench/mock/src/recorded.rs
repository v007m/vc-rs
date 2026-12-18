use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One request an LLM route received, as served by `GET /__requests`: its route, keyed as
/// [`crate::Stats`] keys it (`POST /v1/chat/completions`), and its JSON body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Recorded {
    /// The method and route template.
    pub route: String,
    /// The body as sent: JSON, or its text when it is not JSON.
    pub body: Value,
}
