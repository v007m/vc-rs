use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;

use bytes::Bytes;
use http::{HeaderMap, Method, StatusCode, Uri};

/// A request with every template rendered, ready to send (plain data, D111).
///
/// `Debug` prints header names and the body length, never header values or body bytes, and the
/// URL without its user info or query, because any of them can carry a secret before the
/// redactor sees it.
#[derive(Clone, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct RenderedRequest {
    /// The HTTP method.
    pub method: Method,
    /// The absolute URL: scheme, host, optional port, path and query.
    pub uri: Uri,
    /// The headers to send. Transport-managed headers (`host`, `content-length`) are added on send.
    pub headers: HeaderMap,
    /// The body, empty for none.
    pub body: Bytes,
}

/// The scheme of the address a call to an executor plugin's api type goes to,
/// `vc-plugin://<plugin>/<type>` (D1166).
pub const PLUGIN_SCHEME: &str = "vc-plugin";

impl RenderedRequest {
    /// A request with no headers and no body.
    #[must_use]
    pub fn new(method: Method, uri: Uri) -> Self {
        Self { method, uri, headers: HeaderMap::new(), body: Bytes::new() }
    }

    /// The plugin and the type a call to an executor plugin's api type goes to (D1166):
    /// `("kv", "kv")` for `vc-plugin://kv/kv`; `None` for any other address.
    #[must_use]
    pub fn plugin_target(&self) -> Option<(&str, &str)> {
        if self.uri.scheme_str() != Some(PLUGIN_SCHEME) {
            return None;
        }
        Some((self.uri.host()?, self.uri.path().strip_prefix('/')?))
    }

    /// How events and reports name the request (D1166): its method and URL, or, for a call to
    /// a plugin's api type, no method and `<plugin>/<type>`.
    #[must_use]
    pub fn shown(&self) -> (&str, String) {
        match self.plugin_target() {
            Some((plugin, type_name)) => ("", format!("{plugin}/{type_name}")),
            None => (self.method.as_str(), self.uri.to_string()),
        }
    }
}

/// The `host` a request to `uri` carries on the wire (D438): the host, lowercased, then `:port`
/// only when the port is not the scheme's default. `None` when `uri` has no host.
///
/// The request signer signs this value and the HTTP transport sends it, so both derive it here.
#[must_use]
pub fn wire_host(uri: &Uri) -> Option<String> {
    let host = uri.host()?.to_ascii_lowercase();
    let default = match uri.scheme_str() {
        Some("https" | "wss" | "grpcs") => Some(443),
        Some("http" | "ws" | "grpc") => Some(80),
        _ => None,
    };
    Some(match uri.port_u16() {
        Some(port) if Some(port) != default => format!("{host}:{port}"),
        _ => host,
    })
}

impl fmt::Debug for RenderedRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderedRequest")
            .field("method", &self.method)
            .field("uri", &UriShown(&self.uri))
            .field("headers", &HeaderNames(&self.headers))
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// A response as received, its body decoded and capped (plain data, D111).
///
/// `Debug` hides header values and body bytes, like [`RenderedRequest`].
#[derive(Clone, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct HttpResponse {
    /// The status code.
    pub status: StatusCode,
    /// The response headers, `content-encoding` included as sent.
    pub headers: HeaderMap,
    /// The body after decoding (gzip, br, zstd).
    pub body: Bytes,
    /// Bytes received on the wire for the body, before decoding.
    pub wire_size: u64,
    /// The trailers sent after the body: a gRPC call's status, empty for HTTP/1.1 (D787).
    pub trailers: HeaderMap,
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &HeaderNames(&self.headers))
            .field("body_len", &self.body.len())
            .field("wire_size", &self.wire_size)
            .field("trailers", &HeaderNames(&self.trailers))
            .finish()
    }
}

/// Prints the names in a header map, never the values.
struct HeaderNames<'a>(&'a HeaderMap);

impl fmt::Debug for HeaderNames<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.0.keys().map(http::HeaderName::as_str)).finish()
    }
}

/// Prints a URL's scheme, host, port and path; a query shows only as `?<hidden>`, and user info
/// never shows.
struct UriShown<'a>(&'a Uri);

impl fmt::Debug for UriShown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let uri = self.0;
        if let (Some(scheme), Some(host)) = (uri.scheme_str(), uri.host()) {
            write!(f, "{scheme}://{host}")?;
        }
        if let Some(port) = uri.port_u16() {
            write!(f, ":{port}")?;
        }
        f.write_str(uri.path())?;
        if uri.query().is_some() {
            f.write_str("?<hidden>")?;
        }
        Ok(())
    }
}

/// How long each phase of one exchange took.
///
/// `dns`, `connect` and `tls` are `None` when the phase did not happen: a reused connection, an
/// IP-literal host (no DNS), or plain HTTP (no TLS).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Timing {
    /// Resolving the host name.
    pub dns: Option<std::time::Duration>,
    /// Opening the TCP connection.
    pub connect: Option<std::time::Duration>,
    /// The TLS handshake.
    pub tls: Option<std::time::Duration>,
    /// From the start of the send to the response head.
    pub first_byte: std::time::Duration,
    /// Reading and decoding the body after the head.
    pub download: std::time::Duration,
    /// The whole exchange.
    pub total: std::time::Duration,
}

/// The HTTP version an exchange used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum HttpVersion {
    /// HTTP/1.1 (or 1.0).
    #[default]
    Http1,
    /// HTTP/2, negotiated by ALPN.
    Http2,
}

/// The connection an exchange went over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct ConnectionInfo {
    /// `true` when a pooled connection was reused, so no DNS, connect or TLS time was spent.
    pub reused: bool,
    /// The negotiated protocol.
    pub protocol: HttpVersion,
    /// The peer address, when known (a proxy's address when sent through one).
    pub remote: Option<SocketAddr>,
    /// The `id` of the client identity whose connection pool sent the exchange (D351); `None`
    /// when no client certificate was offered.
    pub client_cert: Option<Arc<str>>,
}

/// One request and its response, with timings: what a `Transport` returns.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct Exchange {
    /// The request as sent, after hooks and auth.
    pub request: RenderedRequest,
    /// The response.
    pub response: HttpResponse,
    /// Per-phase timings.
    pub timing: Timing,
    /// The connection used.
    pub connection: ConnectionInfo,
    /// What a stream call received after this opening response, in order (D380); empty for
    /// `http` and `graphql`, and when no stream opened.
    pub messages: Vec<StreamMessage>,
}

/// One message a stream call received (D379), as its checks and `response.messages` read it.
///
/// `Debug` prints the field names, never their values, which can carry a secret before the
/// redactor sees them.
#[derive(Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct StreamMessage {
    /// Its fields by name: `event`, `data`, `id`, `retry` and `text` on `sse`; `type`, `data`,
    /// `text`, `code` and `reason` on `websocket`. A field the message lacks is absent.
    pub fields: serde_json::Map<String, serde_json::Value>,
    /// When it arrived: its offset from the request's start, which keeps counting across a
    /// reconnect (D1175). Zero on a message no stream call read.
    pub at: std::time::Duration,
}

impl fmt::Debug for StreamMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.fields.keys().collect::<Vec<_>>();
        f.debug_struct("StreamMessage").field("fields", &names).field("at", &self.at).finish()
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use http::header::{AUTHORIZATION, CONTENT_TYPE};
    use http::{HeaderMap, HeaderValue, Method, StatusCode, Uri};

    use super::{HttpResponse, RenderedRequest, StreamMessage, wire_host};

    #[test]
    fn a_plugin_call_is_shown_as_its_plugin_and_type() {
        let call = RenderedRequest::new(Method::POST, Uri::from_static("vc-plugin://kv/cache"));
        assert_eq!(call.plugin_target(), Some(("kv", "cache")));
        assert_eq!(call.shown(), ("", "kv/cache".to_owned()));
        let http = RenderedRequest::new(Method::GET, Uri::from_static("http://h/p?q=1"));
        assert_eq!(http.plugin_target(), None);
        assert_eq!(http.shown(), ("GET", "http://h/p?q=1".to_owned()));
    }

    fn secret_headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer s3cret"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers
    }

    #[test]
    fn debug_shows_header_names_but_never_values_or_body() {
        let mut request = RenderedRequest::new(Method::POST, Uri::from_static("http://h/p"));
        request.headers = secret_headers();
        request.body = Bytes::from_static(b"password=hunter2");
        let text = format!("{request:?}");
        assert!(text.contains("authorization") && text.contains("content-type"), "{text}");
        assert!(text.contains("body_len: 16"), "{text}");
        assert!(!text.contains("s3cret") && !text.contains("hunter2"), "{text}");
    }

    #[test]
    fn response_debug_hides_values_too() {
        let body = Bytes::from_static(b"token=abc");
        let response = HttpResponse {
            status: StatusCode::OK,
            headers: secret_headers(),
            body,
            wire_size: 7,
            trailers: HeaderMap::new(),
        };
        let text = format!("{response:?}");
        assert!(text.contains("200") && text.contains("authorization") && text.contains("wire_size: 7"), "{text}");
        assert!(!text.contains("s3cret") && !text.contains("token=abc"), "{text}");
    }

    #[test]
    fn debug_shows_the_url_without_its_query_or_user_info() {
        let uri = Uri::from_static("https://bob:pw-1@api.test:8443/users/7?token=s3cret&x=1");
        let text = format!("{:?}", RenderedRequest::new(Method::GET, uri));
        assert!(text.contains("uri: https://api.test:8443/users/7?<hidden>,"), "{text}");
        assert!(!text.contains("s3cret") && !text.contains("pw-1") && !text.contains("bob"), "{text}");
        let plain = format!("{:?}", RenderedRequest::new(Method::GET, Uri::from_static("http://h/p")));
        assert!(plain.contains("uri: http://h/p,"), "{plain}");
        let relative = format!("{:?}", RenderedRequest::new(Method::GET, Uri::from_static("/p?q=1")));
        assert!(relative.contains("uri: /p?<hidden>,"), "{relative}");
    }

    #[test]
    fn the_wire_host_is_lowercase_with_a_port_only_off_the_default() {
        let host = |uri: &'static str| wire_host(&Uri::from_static(uri));
        assert_eq!(host("https://API.Example.com/p"), Some("api.example.com".to_owned()));
        assert_eq!(host("https://h:443/"), Some("h".to_owned()));
        assert_eq!(host("http://h:80/"), Some("h".to_owned()));
        assert_eq!(host("wss://h:443/"), Some("h".to_owned()));
        assert_eq!(host("ws://h:80/"), Some("h".to_owned()));
        assert_eq!(host("https://h:80/"), Some("h:80".to_owned()));
        assert_eq!(host("http://h:443/"), Some("h:443".to_owned()));
        assert_eq!(host("http://[::1]:8080/"), Some("[::1]:8080".to_owned()));
        assert_eq!(host("/relative"), None);
    }

    #[test]
    fn message_debug_shows_field_names_but_never_values() {
        let fields = serde_json::json!({ "event": "token", "data": "s3cret" });
        let fields = fields.as_object().cloned().unwrap_or_default();
        let message = StreamMessage { fields, at: std::time::Duration::from_millis(12) };
        let text = format!("{message:?}");
        assert!(text.contains("\"data\"") && text.contains("\"event\"") && text.contains("12ms"), "{text}");
        assert!(!text.contains("s3cret") && !text.contains("token"), "{text}");
    }

    #[test]
    fn a_new_request_has_no_headers_or_body() {
        let request = RenderedRequest::new(Method::GET, Uri::from_static("http://h/"));
        assert!(request.headers.is_empty() && request.body.is_empty());
    }
}
