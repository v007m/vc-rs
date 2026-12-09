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

/// The status a PUT with a body of `size` bytes gets from a listener answering with [`Accept`].
async fn status_for(size: usize) -> Result<StatusCode, Box<dyn Error>> {
    let listening = HttpListener::new().listen(local()).await?;
    let address = listening.address();
    let (stop, stopped) = oneshot::channel::<()>();
    let served = tokio::spawn(listening.serve(Arc::new(Accept), Box::pin(async move { drop(stopped.await) })));
    let mut request = RenderedRequest::new(Method::PUT, Uri::try_from(format!("http://{address}/users/7"))?);
    request.body = Bytes::from(vec![b'x'; size]);
    let client = client()?;
    let exchange = client.send(request, &SendContext::default()).await?;
    let _ = stop.send(());
    served.await??;
    Ok(exchange.response.status)
}

#[tokio::test]
async fn a_body_over_the_limit_gets_413() -> TestResult {
    assert_eq!(status_for(MAX_BODY + 1).await?, StatusCode::PAYLOAD_TOO_LARGE);
    Ok(())
}

#[tokio::test]
async fn a_body_of_exactly_16_mib_reaches_the_handler() -> TestResult {
    assert_eq!(status_for(16 * 1024 * 1024).await?, StatusCode::OK);
    Ok(())
}
