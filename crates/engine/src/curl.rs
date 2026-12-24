//! A request as a curl command (D229, D1583): the method, the URL, each header and the body,
//! every value as the run masked it. The auth vc applies stays out, and a comment says so.

use std::fmt::Write as _;

use vc_model::{RenderedRequest, cut_body};

/// The most bytes of a body the command carries.
const BODY_BYTES: usize = 64 * 1024;

/// The headers that carry the auth vc applies, which a command leaves out.
const AUTH: [&str; 2] = ["authorization", "proxy-authorization"];

/// `request` as it was sent, as a curl command for a POSIX shell.
///
/// A `#` comment comes first for each thing it leaves out: the auth headers, and a body past
/// 64 KiB. A call to a plugin's api type is not HTTP, and gives only a comment saying so.
#[must_use]
pub fn curl_of(request: &RenderedRequest) -> String {
    let (method, url) = request.shown();
    if method.is_empty() {
        return format!("# {url} is a plugin's api type, which is not sent over HTTP\n");
    }
    let mut notes = String::new();
    let sent = request.headers.iter().filter(|(name, _)| !AUTH.contains(&name.as_str()));
    let headers: Vec<(&str, String)> =
        sent.map(|(name, value)| (name.as_str(), String::from_utf8_lossy(value.as_bytes()).into_owned())).collect();
    if headers.len() < request.headers.len() {
        notes.push_str("# the authorization header is left out: vc applies the auth\n");
    }
    let mut curl = command(method, &url, headers.iter().map(|(name, value)| (*name, value.as_str())));
    let (body, cut) = cut_body(&request.body, BODY_BYTES);
    if let Some(body) = body {
        let _ = write!(curl, " \\\n  --data-raw {}", quoted(&body));
    }
    if cut {
        notes.push_str("# the body is cut at 64 KiB\n");
    }
    notes + &curl
}

/// `curl -X GET 'url'` and a `-H` for each header.
pub fn command<'a>(method: &str, url: &str, headers: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut curl = format!("curl -X {method} {}", quoted(url));
    for (name, value) in headers {
        let _ = write!(curl, " \\\n  -H {}", quoted(&format!("{name}: {value}")));
    }
    curl
}

/// `text` in single quotes, for a POSIX shell.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
#[path = "curl_tests.rs"]
mod tests;
