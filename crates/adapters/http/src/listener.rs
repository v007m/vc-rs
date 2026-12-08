//! [`HttpListener`]: the `vc mock` port (D995), HTTP/1 on hyper's server, one task per
//! connection. Each request body is read in full, up to [`MAX_BODY`], before the handler sees it.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use http::{Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};
use vc_interfaces::{HttpListen, ListenError, Listening, RequestHandler, StopSignal};

/// The largest request body answered; a larger one gets 413 (D1002).
pub const MAX_BODY: usize = 16 * 1024 * 1024;

/// Binds local ports for `vc mock`.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct HttpListener;

impl HttpListener {
    /// A listener.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl HttpListen for HttpListener {
    async fn listen(&self, address: SocketAddr) -> Result<Box<dyn Listening>, ListenError> {
        let failed = |error: std::io::Error| ListenError::new(address.to_string(), error.to_string());
        let socket = TcpListener::bind(address).await.map_err(failed)?;
        let bound = socket.local_addr().map_err(failed)?;
        Ok(Box::new(Bound { socket, bound }))
    }
}

struct Bound {
    socket: TcpListener,
    bound: SocketAddr,
}

#[async_trait]
impl Listening for Bound {
    fn address(&self) -> SocketAddr {
        self.bound
    }

    async fn serve(self: Box<Self>, handler: Arc<dyn RequestHandler>, mut stop: StopSignal) -> Result<(), ListenError> {
        loop {
            tokio::select! {
                () = &mut stop => return Ok(()),
                accepted = self.socket.accept() => match accepted {
                    Ok((stream, _)) => connect(stream, Arc::clone(&handler)),
                    Err(error) => return Err(ListenError::new(self.bound.to_string(), error.to_string())),
                },
            }
        }
    }
}

/// Answers one connection's requests on a task of its own.
fn connect(stream: TcpStream, handler: Arc<dyn RequestHandler>) {
    let service = service_fn(move |request| answer(Arc::clone(&handler), request));
    tokio::spawn(async move {
        // A client that hangs up mid-request ends only its own connection.
        let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), service).await;
    });
}

async fn answer(
    handler: Arc<dyn RequestHandler>,
    request: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let (parts, body) = request.into_parts();
    let Ok(collected) = Limited::new(body, MAX_BODY).collect().await else {
        return Ok(too_large());
    };
    let response = handler.handle(Request::from_parts(parts, collected.to_bytes())).await;
    Ok(response.map(Full::new))
}

/// 413, for a body over [`MAX_BODY`] or one the client did not finish sending.
fn too_large() -> Response<Full<Bytes>> {
    let mut response = Response::new(Full::new(Bytes::from_static(b"the request body is over 16 MiB\n")));
    *response.status_mut() = StatusCode::PAYLOAD_TOO_LARGE;
    response
}
