//! [`HttpListener`]: the `vc mock` port (D995), HTTP/1 on hyper's server, one task per
//! connection. Each request body is read in full, up to [`MAX_BODY`], before the handler sees it.

use std::convert::Infallible;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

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

/// How long `serve` waits before accepting again once the process runs out of file descriptors
/// or memory, as hyper and axum do: the next accept would fail the same way straight away.
const BACKOFF: Duration = Duration::from_secs(1);

/// `accept` errors that mean the process is out of a resource for now: `ENOMEM`, `ENFILE`,
/// `EMFILE` and `ENOBUFS`.
#[cfg(target_os = "linux")]
const OUT_OF_RESOURCES: [i32; 4] = [12, 23, 24, 105];
#[cfg(all(unix, not(target_os = "linux")))]
const OUT_OF_RESOURCES: [i32; 4] = [12, 23, 24, 55];
#[cfg(windows)]
const OUT_OF_RESOURCES: [i32; 2] = [10024, 10055];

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
            let accepted = tokio::select! {
                () = &mut stop => return Ok(()),
                accepted = self.socket.accept() => accepted,
            };
            match accepted {
                Ok((stream, _)) => connect(stream, Arc::clone(&handler)),
                Err(error) => {
                    if matches!(self.recover(&error, &mut stop).await?, Next::Stop) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

/// What `serve` does after a failed accept that it recovered from.
enum Next {
    Accept,
    Stop,
}

impl Bound {
    /// Waits out a temporary accept error, or returns one the port cannot recover from.
    async fn recover(&self, error: &io::Error, stop: &mut StopSignal) -> Result<Next, ListenError> {
        let Some(wait) = pause_for(error) else {
            return Err(ListenError::new(self.bound.to_string(), error.to_string()));
        };
        tokio::select! {
            () = stop => Ok(Next::Stop),
            () = tokio::time::sleep(wait) => Ok(Next::Accept),
        }
    }
}

/// How long to wait before the next accept, or `None` when the error ends `serve`. A client
/// that gave up during the handshake costs nothing; running out of descriptors costs [`BACKOFF`].
fn pause_for(error: &io::Error) -> Option<Duration> {
    use io::ErrorKind::{
        ConnectionAborted, ConnectionRefused, ConnectionReset, HostUnreachable, Interrupted, NetworkDown,
        NetworkUnreachable, OutOfMemory, TimedOut, WouldBlock,
    };
    match error.kind() {
        ConnectionAborted | ConnectionRefused | ConnectionReset | HostUnreachable | Interrupted | NetworkDown
        | NetworkUnreachable | TimedOut | WouldBlock => Some(Duration::ZERO),
        OutOfMemory => Some(BACKOFF),
        _ => error.raw_os_error().filter(|code| OUT_OF_RESOURCES.contains(code)).map(|_| BACKOFF),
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

#[cfg(test)]
#[path = "listener_tests.rs"]
mod tests;
