//! `HttpTransport` carrying gRPC calls (D787): HTTP/2 only, by prior knowledge in the clear and by
//! ALPN over TLS, with the answer's trailers read.

use std::error::Error;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, TE};
use http::{HeaderValue, Method, StatusCode, Uri};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use vc_adapter_http::{HttpOptions, HttpTransport, TlsOptions};
use vc_interfaces::{SendContext, Transport, TransportError};
use vc_mock_server::{MockServer, MockTls};
use vc_model::{Exchange, HttpVersion, RenderedRequest};
use vc_testkit::TestPki;

type TestResult = Result<(), Box<dyn Error>>;

/// A framed `orders.v1.GetOrderRequest` for `id` (field 1, a string of at most 127 bytes).
fn get_order(id: &str) -> Bytes {
    let length = u8::try_from(id.len() + 2).unwrap_or(u8::MAX);
    let head = [0, 0, 0, 0, length, 0x0a, u8::try_from(id.len()).unwrap_or(u8::MAX)];
    Bytes::from([head.as_slice(), id.as_bytes()].concat())
}

async fn call(transport: &HttpTransport, base: &str, rpc: &str, id: &str) -> Result<Exchange, TransportError> {
    let uri = Uri::try_from(format!("{base}/orders.v1.OrderService/{rpc}"))
        .map_err(|error| TransportError::InvalidRequest { reason: error.to_string() })?;
    let mut request = RenderedRequest::new(Method::POST, uri);
    request.headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc"));
    request.headers.insert(TE, HeaderValue::from_static("trailers"));
    request.body = get_order(id);
    transport.send(request, &SendContext::default()).await
}

fn trailer<'a>(exchange: &'a Exchange, name: &str) -> &'a str {
    exchange.response.trailers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
}

#[tokio::test]
async fn speaks_h2_by_prior_knowledge_to_a_cleartext_server_and_reads_the_trailers() -> TestResult {
    let mock = MockServer::start().await?;
    let base = format!("grpc://{}", mock.addr());
    let exchange = call(&HttpTransport::new(&HttpOptions::default())?, &base, "GetOrder", "o-1").await?;
    assert_eq!((exchange.response.status, exchange.connection.protocol), (StatusCode::OK, HttpVersion::Http2));
    assert_eq!((trailer(&exchange, "grpc-status"), trailer(&exchange, "x-request-id")), ("0", "mock-request-1"));
    let body = exchange.response.body.as_ref();
    assert_eq!(body.first(), Some(&0), "one uncompressed frame");
    assert!(body.windows(3).any(|window| window == b"o-1"), "{body:?}");
    assert_eq!(exchange.request.uri.scheme_str(), Some("grpc"), "the exchange keeps the URL as given");
    Ok(())
}

#[tokio::test]
async fn reads_a_status_sent_in_the_trailers_alone() -> TestResult {
    let mock = MockServer::start().await?;
    let base = format!("grpc://{}", mock.addr());
    let transport = HttpTransport::new(&HttpOptions::default())?;
    let missing = call(&transport, &base, "GetOrder", "nope").await?;
    assert_eq!((trailer(&missing, "grpc-status"), trailer(&missing, "grpc-message")), ("5", "order nope not found"));
    assert!(missing.response.body.is_empty());
    let unknown = call(&transport, &base, "Cancel", "o-1").await?;
    assert_eq!(trailer(&unknown, "grpc-status"), "12");
    assert!(unknown.connection.reused, "both calls share one h2 connection");
    Ok(())
}

#[tokio::test]
async fn a_plain_http_call_to_the_same_server_still_speaks_http1() -> TestResult {
    let mock = MockServer::start().await?;
    let request = RenderedRequest::new(Method::GET, Uri::try_from(format!("{}/echo", mock.base_url()))?);
    let exchange = HttpTransport::new(&HttpOptions::default())?.send(request, &SendContext::default()).await?;
    assert_eq!(exchange.connection.protocol, HttpVersion::Http1);
    assert!(exchange.response.trailers.is_empty());
    Ok(())
}

fn trusting(pki: &TestPki) -> Result<HttpTransport, Box<dyn Error>> {
    let tls = TlsOptions { ca: vec![pki.ca_pem().into_bytes()], ..TlsOptions::default() };
    Ok(HttpTransport::new(&HttpOptions { tls, ..HttpOptions::default() })?)
}

fn tls_mock(pki: &TestPki) -> MockTls {
    let server = pki.server();
    MockTls::new(vec![server.cert_der().to_vec()], server.key_der().to_vec())
}

#[tokio::test]
async fn negotiates_h2_by_alpn_over_tls() -> TestResult {
    let pki = TestPki::new()?;
    let mock = MockServer::start_tls(tls_mock(&pki).h2()).await?;
    let base = format!("grpcs://localhost:{}", mock.addr().port());
    let exchange = call(&trusting(&pki)?, &base, "GetOrder", "o-2").await?;
    assert_eq!((exchange.connection.protocol, trailer(&exchange, "grpc-status")), (HttpVersion::Http2, "0"));
    assert!(exchange.timing.tls.is_some());
    Ok(())
}

#[tokio::test]
async fn a_tls_server_that_does_not_pick_h2_is_v5134_before_any_request() -> TestResult {
    let pki = TestPki::new()?;
    let mock = MockServer::start_tls(tls_mock(&pki)).await?;
    let base = format!("grpcs://localhost:{}", mock.addr().port());
    let error = call(&trusting(&pki)?, &base, "GetOrder", "o-1").await.err();
    let host = format!("localhost:{}", mock.addr().port());
    assert!(matches!(&error, Some(TransportError::NoHttp2 { host: named }) if *named == host), "{error:?}");
    assert_eq!(error.map(|error| error.code().to_string()).as_deref(), Some("V5134"));
    assert!(mock.stats().await?.requests.is_empty(), "nothing reached the server");
    Ok(())
}

#[tokio::test]
async fn a_cleartext_server_that_answers_in_http1_is_a_protocol_error_that_names_h2c() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await?;
        let mut preface = [0; 24];
        stream.read_exact(&mut preface).await?;
        stream.write_all(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await?;
        Ok::<_, std::io::Error>(preface)
    });
    let error = call(&HttpTransport::new(&HttpOptions::default())?, &format!("grpc://{addr}"), "GetOrder", "o-1").await;
    assert_eq!(&server.await??[..3], b"PRI", "the client sent the HTTP/2 preface");
    let reason = match error {
        Err(TransportError::Protocol { reason }) => reason,
        other => return Err(format!("expected a protocol error, got {other:?}").into()),
    };
    assert!(reason.ends_with("does the server accept h2c?)"), "{reason}");
    Ok(())
}
