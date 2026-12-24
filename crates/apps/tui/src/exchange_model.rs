//! An exchange as the Run tab keeps it for its Exchange view (D1567): the request and response
//! lines, headers and bodies, the timing phases, the stream's messages and the asking pipes'
//! notes. The run has masked it; a body is kept up to [`BODY_BYTES`].

use std::time::Duration;

use vc_engine::{Exchange, curl_of, cut_body};

use crate::theme::clean;

/// The most bytes of a body kept and shown; the rest is counted.
pub const BODY_BYTES: usize = 64 * 1024;

/// A request's or response's body as shown: pretty JSON when the kept bytes parse, else text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    /// Its lines, cleaned.
    pub lines: Vec<String>,
    /// The body's whole size in bytes.
    pub size: usize,
    /// Whether it was cut at [`BODY_BYTES`].
    pub cut: bool,
}

/// One kept exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptExchange {
    /// `POST https://api.test/users`, or `<plugin>/<type>` for a plugin's api type.
    pub request: String,
    /// The request's headers, `name: value`, cleaned.
    pub request_headers: Vec<String>,
    /// The request's body.
    pub request_body: Body,
    /// The response's status code.
    pub status: u16,
    /// The response's headers.
    pub response_headers: Vec<String>,
    /// The response's body.
    pub response_body: Body,
    /// The time of each phase, `None` when it was not spent (a reused connection's).
    pub phases: [(&'static str, Option<Duration>); 5],
    /// The whole exchange's time.
    pub total: Duration,
    /// Whether a pooled connection was reused.
    pub reused: bool,
    /// A stream's messages, `+12ms  data: …` a line each.
    pub messages: Vec<String>,
    /// What its asking pipes got, a line each (D1521).
    pub asked: Vec<String>,
    /// The request as a curl command, its auth left out (D1583); not cleaned, as it is copied.
    pub curl: String,
}

impl KeptExchange {
    /// The exchange as kept, with the lines of its asking pipes' notes.
    pub fn new(exchange: &Exchange, asked: Vec<String>) -> Self {
        let (method, target) = exchange.request.shown();
        let timing = &exchange.timing;
        let phases = [
            ("dns", timing.dns),
            ("connect", timing.connect),
            ("tls", timing.tls),
            ("first byte", Some(timing.first_byte)),
            ("download", Some(timing.download)),
        ];
        Self {
            request: clean(format!("{method} {target}").trim_start()),
            request_headers: exchange
                .request
                .headers
                .iter()
                .map(|(name, value)| header(name.as_str(), value.as_bytes()))
                .collect(),
            request_body: body(&exchange.request.body),
            status: exchange.response.status.as_u16(),
            response_headers: exchange
                .response
                .headers
                .iter()
                .map(|(name, value)| header(name.as_str(), value.as_bytes()))
                .collect(),
            response_body: body(&exchange.response.body),
            phases,
            total: timing.total,
            reused: exchange.connection.reused,
            messages: exchange.messages.iter().map(|message| message_line(message.at, &message.fields)).collect(),
            asked,
            curl: curl_of(&exchange.request),
        }
    }

    /// About how many bytes it holds, which the run's cap counts.
    pub fn bytes(&self) -> usize {
        let texts =
            [&self.request_headers, &self.request_body.lines, &self.response_headers, &self.response_body.lines];
        let lists = texts.into_iter().chain([&self.messages, &self.asked]);
        lists.flat_map(|lines| lines.iter()).map(String::len).sum::<usize>() + self.request.len() + self.curl.len()
    }
}

/// `name: value`, cleaned.
fn header(name: &str, value: &[u8]) -> String {
    clean(&format!("{name}: {}", String::from_utf8_lossy(value)))
}

/// `bytes` as shown: cut at [`BODY_BYTES`] as the history cuts a body, then pretty JSON when
/// what is kept parses, else its text, invalid UTF-8 replaced.
pub fn body(bytes: &[u8]) -> Body {
    let (text, cut) = cut_body(bytes, BODY_BYTES);
    let text = text.unwrap_or_default();
    let pretty =
        serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|json| serde_json::to_string_pretty(&json).ok());
    Body { lines: pretty.as_deref().unwrap_or(&text).lines().map(clean).collect(), size: bytes.len(), cut }
}

/// `+12ms  data: {"delta":"Hi"}`: when it came, then its fields.
fn message_line(at: Duration, fields: &serde_json::Map<String, serde_json::Value>) -> String {
    let shown: Vec<String> = fields.iter().map(|(name, value)| format!("{name}: {}", text_of(value))).collect();
    clean(&format!("+{}ms  {}", at.as_millis(), shown.join("  ")))
}

/// A field's value: a string as it is, anything else as JSON.
fn text_of(value: &serde_json::Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), ToOwned::to_owned)
}

#[cfg(test)]
#[path = "exchange_model_tests.rs"]
mod tests;
