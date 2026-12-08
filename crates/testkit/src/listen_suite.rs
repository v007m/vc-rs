use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use http::{HeaderValue, Method, Request, Response, StatusCode, Uri};
use tokio::sync::oneshot;
use vc_interfaces::{HttpListen, Listening, RequestHandler, SendContext, Transport};
use vc_model::{Exchange, RenderedRequest};

/// How long a stopped server has to end.
const STOP_WITHIN: Duration = Duration::from_secs(5);

/// The contract every [`HttpListen`] meets (D112): port 0 binds a port the OS chose, and a port
/// already in use is an error naming it.
///
/// # Panics
///
/// When `listen` breaks the contract.
pub async fn http_listen_suite(listen: &dyn HttpListen) {
    let first = listen.listen(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).await;
    assert!(first.is_ok(), "binding port 0 on loopback failed: {:?}", first.as_ref().err());
    let Ok(first) = first else { return };
    let taken = first.address();
    assert_ne!(taken.port(), 0, "port 0 names the port the OS chose");
    let again = listen.listen(taken).await;
    assert!(again.is_err(), "a second bind of {taken} succeeded");
    if let Err(error) = again {
        assert_eq!(error.address, taken.to_string(), "the error names the address asked for");
    }
}

/// The contract every [`Listening`] on loopback meets (D112), checked by sending through `client`.
///
/// Each request reaches the handler with its method, path, query, headers and body; the
/// handler's status, headers and body come back; and the stop signal ends `serve` cleanly.
///
/// # Panics
///
/// When `listening` breaks the contract.
pub async fn listening_suite(listening: Box<dyn Listening>, client: &dyn Transport) {
    let base = format!("http://{}", listening.address());
    let (stop, stopped) = oneshot::channel::<()>();
    let served = tokio::spawn(listening.serve(Arc::new(Echo), Box::pin(async move { drop(stopped.await) })));
    hands_the_request_to_the_handler(client, &base).await;
    answers_a_request_with_no_body(client, &base).await;
    let _ = stop.send(());
    let ended = tokio::time::timeout(STOP_WITHIN, served).await;
    assert!(matches!(ended, Ok(Ok(Ok(())))), "serve ends with Ok once stopped: {ended:?}");
}

/// The contract every [`RequestHandler`] meets: a request of any method, with or without a
/// body, gets an answer, and requests handled at the same time do not wait on each other.
///
/// # Panics
///
/// When `handler` breaks the contract.
pub async fn request_handler_suite(handler: &dyn RequestHandler) {
    let asked = |method: Method, target: &str, body: &'static [u8]| {
        let mut request = Request::new(Bytes::from_static(body));
        *request.method_mut() = method;
        *request.uri_mut() = Uri::try_from(target).unwrap_or_default();
        request
    };
    let both = async {
        tokio::join!(
            handler.handle(asked(Method::GET, "/", b"")),
            handler.handle(asked(Method::POST, "/items?full=1", b"{\"a\":1}")),
        )
    };
    let answered = tokio::time::timeout(STOP_WITHIN, both).await;
    assert!(answered.is_ok(), "two requests at once were not both answered within {STOP_WITHIN:?}");
    let odd = handler.handle(asked(Method::from_bytes(b"PURGE").unwrap_or_default(), "/nothing/here", b"x"));
    assert!(tokio::time::timeout(STOP_WITHIN, odd).await.is_ok(), "a request of an odd method was not answered");
}

/// Answers 201 with `x-echo: <method> <path and query> <x-trace>` and the request's body.
struct Echo;

#[async_trait]
impl RequestHandler for Echo {
    async fn handle(&self, request: Request<Bytes>) -> Response<Bytes> {
        let trace = request.headers().get("x-trace").and_then(|value| value.to_str().ok()).unwrap_or("-");
        let target = request.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str);
        let echo = format!("{} {target} {trace}", request.method());
        let mut response = Response::new(request.into_body());
        *response.status_mut() = StatusCode::CREATED;
        if let Ok(value) = HeaderValue::from_str(&echo) {
            response.headers_mut().insert("x-echo", value);
        }
        response
    }
}

async fn send(client: &dyn Transport, request: RenderedRequest) -> Option<Exchange> {
    let shown = format!("{} {}", request.method, request.uri);
    let result = client.send(request, &SendContext::default()).await;
    assert_eq!(result.as_ref().err(), None, "sending {shown} failed");
    result.ok()
}

async fn hands_the_request_to_the_handler(client: &dyn Transport, base: &str) {
    let uri = Uri::try_from(format!("{base}/items/7?full=1")).unwrap_or_default();
    let mut request = RenderedRequest::new(Method::POST, uri);
    request.headers.insert("x-trace", HeaderValue::from_static("t-1"));
    request.body = Bytes::from_static(b"{\"a\":1}");
    let Some(exchange) = send(client, request).await else { return };
    assert_eq!(exchange.response.status, StatusCode::CREATED);
    assert_eq!(
        exchange.response.headers.get("x-echo").map(HeaderValue::as_bytes),
        Some(&b"POST /items/7?full=1 t-1"[..])
    );
    assert_eq!(exchange.response.body, Bytes::from_static(b"{\"a\":1}"), "the body arrives whole");
}

async fn answers_a_request_with_no_body(client: &dyn Transport, base: &str) {
    let uri = Uri::try_from(format!("{base}/")).unwrap_or_default();
    let Some(exchange) = send(client, RenderedRequest::new(Method::GET, uri)).await else { return };
    assert_eq!(exchange.response.status, StatusCode::CREATED);
    assert_eq!(exchange.response.headers.get("x-echo").map(HeaderValue::as_bytes), Some(&b"GET / -"[..]));
    assert!(exchange.response.body.is_empty(), "no body was sent, so none comes back");
}

#[cfg(test)]
mod tests {
    use super::{Echo, request_handler_suite};

    #[tokio::test]
    async fn the_echo_handler_meets_the_request_handler_contract() {
        request_handler_suite(&Echo).await;
    }
}
