//! Answering HTTP requests on a local port, for `vc mock` (D995).

use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;

/// What ends a [`Listening::serve`]: a future that resolves when the server should stop.
pub type StopSignal = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Turns one request, its body read in full, into the response to send.
#[async_trait]
pub trait RequestHandler: Send + Sync {
    /// The response to `request`. A handler always answers; a failure is a response too.
    async fn handle(&self, request: http::Request<Bytes>) -> http::Response<Bytes>;
}

/// Opens a port that HTTP requests arrive on.
#[async_trait]
pub trait HttpListen: Send + Sync {
    /// Binds `address`; port 0 takes a free one, which [`Listening::address`] then names.
    ///
    /// # Errors
    ///
    /// [`ListenError`] when the address cannot be bound, such as a port already in use.
    async fn listen(&self, address: SocketAddr) -> Result<Box<dyn Listening>, ListenError>;
}

/// A bound port, not yet answering.
#[async_trait]
pub trait Listening: Send {
    /// The address bound, with the port the OS chose when 0 was asked for.
    fn address(&self) -> SocketAddr;

    /// Answers each request with `handler` until `stop` resolves. A request body over the
    /// listener's limit is answered with 413 without reaching `handler`.
    ///
    /// # Errors
    ///
    /// [`ListenError`] when the port stops accepting connections.
    async fn serve(self: Box<Self>, handler: Arc<dyn RequestHandler>, stop: StopSignal) -> Result<(), ListenError>;
}

/// Why the port cannot be listened on.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("cannot listen on {address}: {reason}")]
#[non_exhaustive]
pub struct ListenError {
    /// The address asked for.
    pub address: String,
    /// What went wrong.
    pub reason: String,
}

impl ListenError {
    /// An error for `address` and `reason`.
    #[must_use]
    pub fn new(address: impl Into<String>, reason: impl Into<String>) -> Self {
        Self { address: address.into(), reason: reason.into() }
    }
}

#[cfg(test)]
mod tests {
    use super::ListenError;

    #[test]
    fn says_where_and_why_it_cannot_listen() {
        let error = ListenError::new("127.0.0.1:7422", "address in use");
        assert_eq!(error.to_string(), "cannot listen on 127.0.0.1:7422: address in use");
    }
}
