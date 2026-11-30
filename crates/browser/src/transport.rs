//! The playground's network: the demo service's router, called in process. A page has no
//! sockets, so every other host is refused as one that cannot be reached.

use std::fmt;
use std::time::Instant;

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use http::header::{ACCEPT_ENCODING, CONTENT_LENGTH, HOST};
use http::{HeaderMap, HeaderValue, Request, StatusCode, Uri};
use http_body_util::LengthLimitError;
use tower::ServiceExt as _;
use vc_interfaces::{SendContext, Transport, TransportError};
use vc_model::{ConnectionInfo, Exchange, HttpResponse, RenderedRequest, Size, Timing};

/// The hosts the demo service answers on, as the example project's config names them.
pub const DEMO_HOSTS: &[&str] = &["localhost:7421", "127.0.0.1:7421"];

/// What the HTTP adapter asks for; the demo never compresses, but the request is the same.
const ACCEPT: &str = "gzip, br, zstd, deflate";

/// Sends each request to a router in process, as the HTTP adapter sends it over a socket: with
/// `accept-encoding`, `host` and `content-length` added, the body limit kept and the time taken.
#[derive(Clone)]
pub struct InProcessTransport {
    router: Router,
    hosts: Vec<String>,
}

impl fmt::Debug for InProcessTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InProcessTransport").field("hosts", &self.hosts).finish_non_exhaustive()
    }
}

impl InProcessTransport {
    /// `router`, answering on `hosts` (`host:port`); every other host is not reached.
    #[must_use]
    pub fn new(router: Router, hosts: &[&str]) -> Self {
        Self { router, hosts: hosts.iter().map(|host| host.to_ascii_lowercase()).collect() }
    }

    /// The demo service, fresh, on [`DEMO_HOSTS`].
    #[must_use]
    pub fn demo() -> Self {
        Self::new(vc_demo::router(), DEMO_HOSTS)
    }

    /// Checks that `uri` is for one of the hosts, matched without regard to case, over plain
    /// HTTP: every other host is not reached, and `https://` to the demo fails as the handshake
    /// would with `vc run`, since the demo serves plain HTTP.
    fn reach(&self, uri: &Uri) -> Result<(), TransportError> {
        let scheme = uri.scheme_str();
        let Some(authority) = uri.authority().filter(|_| matches!(scheme, Some("http" | "https"))) else {
            return Err(TransportError::InvalidRequest { reason: format!("{uri} is not an http(s) URL") });
        };
        let secure = scheme == Some("https");
        let port = authority.port_u16().unwrap_or(if secure { 443 } else { 80 });
        let host = format!("{}:{port}", authority.host().to_ascii_lowercase());
        if !self.hosts.contains(&host) {
            let reason =
                format!("the playground has no network: only the demo service at {} answers", self.hosts.join(" and "));
            return Err(TransportError::Connect { host, reason });
        }
        if secure {
            let reason = format!("the demo service serves plain HTTP, as it does for `vc run`; write `http://{host}`");
            return Err(TransportError::Tls { host, reason });
        }
        Ok(())
    }

    fn wire_request(&self, request: &RenderedRequest) -> Result<Request<Body>, TransportError> {
        self.reach(&request.uri)?;
        let mut wire = Request::new(Body::from(request.body.clone()));
        *wire.method_mut() = request.method.clone();
        *wire.uri_mut() = request.uri.clone();
        *wire.headers_mut() = request.headers.clone();
        let headers = wire.headers_mut();
        headers.entry(ACCEPT_ENCODING).or_insert(HeaderValue::from_static(ACCEPT));
        if let Some(host) = vc_model::wire_host(&request.uri)
            && let Ok(value) = HeaderValue::from_str(&host)
        {
            headers.entry(HOST).or_insert(value);
        }
        if !request.body.is_empty() {
            headers.entry(CONTENT_LENGTH).or_insert(HeaderValue::from(request.body.len()));
        }
        Ok(wire)
    }
}

#[async_trait]
impl Transport for InProcessTransport {
    async fn send(&self, request: RenderedRequest, ctx: &SendContext) -> Result<Exchange, TransportError> {
        let wire = self.wire_request(&request)?;
        let started = Instant::now();
        let answered = self.router.clone().oneshot(wire).await;
        let response = answered.map_err(|never| TransportError::Protocol { reason: never.to_string() })?;
        let first_byte = started.elapsed();
        let (parts, body) = response.into_parts();
        let limit = usize::try_from(ctx.body_limit.bytes()).unwrap_or(usize::MAX);
        let body = axum::body::to_bytes(body, limit).await.map_err(|error| body_error(error, ctx.body_limit))?;
        let total = started.elapsed();
        let timing = Timing { first_byte, download: total.saturating_sub(first_byte), total, ..Timing::default() };
        let mut headers = parts.headers;
        if sized(parts.status) {
            headers.entry(CONTENT_LENGTH).or_insert(HeaderValue::from(body.len()));
        } else {
            headers.remove(CONTENT_LENGTH);
        }
        let wire_size = u64::try_from(body.len()).unwrap_or(u64::MAX);
        let response = HttpResponse { status: parts.status, headers, body, wire_size, trailers: HeaderMap::new() };
        Ok(Exchange { request, response, timing, connection: ConnectionInfo::default(), messages: Vec::new() })
    }
}

/// Whether a server sends `content-length` with this status, as hyper's does: never for 1xx, 204
/// or 304, though the router sets one; 205 gets `0`.
fn sized(status: StatusCode) -> bool {
    !(status.is_informational() || status == StatusCode::NO_CONTENT || status == StatusCode::NOT_MODIFIED)
}

/// A body over the limit, or one the router could not give.
fn body_error(error: axum::Error, limit: Size) -> TransportError {
    let inner = error.into_inner();
    if inner.downcast_ref::<LengthLimitError>().is_some() {
        return TransportError::BodyTooLarge { limit };
    }
    TransportError::Protocol { reason: inner.to_string() }
}

#[cfg(test)]
mod tests {
    use http::{Method, StatusCode, Uri};
    use vc_interfaces::{SendContext, Transport, TransportError};
    use vc_model::RenderedRequest;
    use vc_testkit::transport_suite;

    use super::{DEMO_HOSTS, InProcessTransport};

    #[tokio::test]
    async fn the_demo_in_process_meets_the_transport_contract() {
        let transport = InProcessTransport::new(vc_demo::router(), DEMO_HOSTS);
        transport_suite(&transport, "http://localhost:7421").await;
    }

    #[tokio::test]
    async fn statuses_without_a_body_answer_as_over_a_socket() {
        for (code, length) in [(204, None), (205, Some("0")), (304, None)] {
            let uri = format!("http://localhost:7421/status/{code}");
            let request = RenderedRequest::new(Method::GET, Uri::try_from(uri).unwrap());
            let exchange = InProcessTransport::demo().send(request, &SendContext::default()).await.unwrap();
            assert_eq!(exchange.response.status.as_u16(), code);
            let sent = exchange.response.headers.get(http::header::CONTENT_LENGTH);
            assert_eq!(sent.map(|value| value.to_str().unwrap()), length, "{code}");
            assert!(exchange.response.body.is_empty(), "{code}");
        }
    }

    #[tokio::test]
    async fn every_other_host_is_not_reached() {
        let transport = InProcessTransport::demo();
        let request = RenderedRequest::new(Method::GET, Uri::from_static("https://users.staging.example/users"));
        let error = transport.send(request, &SendContext::default()).await.unwrap_err();
        let TransportError::Connect { host, reason } = error else { panic!("{error:?}") };
        assert_eq!(host, "users.staging.example:443");
        assert!(reason.contains("only the demo service at localhost:7421"), "{reason}");
    }

    #[tokio::test]
    async fn the_demo_host_matches_in_any_case() {
        let request = RenderedRequest::new(Method::GET, Uri::from_static("http://LocalHost:7421/users"));
        let exchange = InProcessTransport::demo().send(request, &SendContext::default()).await.unwrap();
        assert_eq!(exchange.response.status, StatusCode::OK);
        let shouted = InProcessTransport::new(vc_demo::router(), &["LOCALHOST:7421"]);
        let request = RenderedRequest::new(Method::GET, Uri::from_static("http://localhost:7421/users"));
        assert!(shouted.send(request, &SendContext::default()).await.is_ok());
    }

    #[tokio::test]
    async fn https_to_the_demo_fails_as_a_handshake_with_help() {
        let request = RenderedRequest::new(Method::GET, Uri::from_static("https://localhost:7421/users"));
        let error = InProcessTransport::demo().send(request, &SendContext::default()).await.unwrap_err();
        let TransportError::Tls { host, reason } = &error else { panic!("{error:?}") };
        assert_eq!(host, "localhost:7421");
        assert_eq!(
            reason,
            "the demo service serves plain HTTP, as it does for `vc run`; write `http://localhost:7421`"
        );
        assert_eq!(error.code(), vc_diagnostics::Code::V5105);
    }

    #[tokio::test]
    async fn a_url_without_a_host_is_not_sent() {
        let request = RenderedRequest::new(Method::GET, Uri::from_static("/users"));
        let error = InProcessTransport::demo().send(request, &SendContext::default()).await.unwrap_err();
        assert!(matches!(error, TransportError::InvalidRequest { .. }), "{error:?}");
    }
}
