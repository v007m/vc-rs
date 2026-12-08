//! `HttpListener`, the `vc mock` port, driven by `HttpTransport`: it meets the `HttpListen` and
//! `Listening` contracts (D112), and a body over [`MAX_BODY`] gets 413 without reaching the handler.

use std::error::Error;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use http::{Method, Request, Response, StatusCode, Uri};
use tokio::sync::oneshot;
use vc_adapter_http::{HttpListener, HttpOptions, HttpTransport, MAX_BODY};
use vc_interfaces::{HttpListen, RequestHandler, SendContext, Transport};
use vc_model::RenderedRequest;
use vc_testkit::{http_listen_suite, listening_suite};

type TestResult = Result<(), Box<dyn Error>>;

fn local() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, 0))
}

fn client() -> Result<HttpTransport, Box<dyn Error>> {
    Ok(HttpTransport::new(&HttpOptions::default())?)
}

#[tokio::test]
async fn binds_as_every_listener_does() {
    http_listen_suite(&HttpListener::new()).await;
}

#[tokio::test]
async fn serves_as_every_listener_does() -> TestResult {
    listening_suite(HttpListener::new().listen(local()).await?, &client()?).await;
    Ok(())
}

/// Answers 200; reaching it with an oversized body is a failure.
struct Accept;

#[async_trait]
impl RequestHandler for Accept {
    async fn handle(&self, _: Request<Bytes>) -> Response<Bytes> {
        Response::new(Bytes::new())
    }
}

#[tokio::test]
async fn a_body_over_the_limit_gets_413() -> TestResult {
    let listening = HttpListener::new().listen(local()).await?;
    let address = listening.address();
    let (stop, stopped) = oneshot::channel::<()>();
    let served = tokio::spawn(listening.serve(Arc::new(Accept), Box::pin(async move { drop(stopped.await) })));
    let mut request = RenderedRequest::new(Method::PUT, Uri::try_from(format!("http://{address}/users/7"))?);
    request.body = Bytes::from(vec![b'x'; MAX_BODY + 1]);
    let exchange = client()?.send(request, &SendContext::default()).await?;
    assert_eq!(exchange.response.status, StatusCode::PAYLOAD_TOO_LARGE);
    let _ = stop.send(());
    served.await??;
    Ok(())
}
