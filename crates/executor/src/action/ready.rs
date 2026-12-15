//! What a background `command:` waits for before the next step (D1149): something listening on
//! a localhost port, a url that answers 2xx, or a text in what it wrote. Each is a
//! [`Readiness`], built once from the step's rendered `ready`.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use http::{Method, Uri};
use vc_interfaces::{RunningProcess, SendContext, Transport};
use vc_model::{Ready, RenderedRequest};

/// How long one look at a url may take before it counts as not ready.
const ASK: Duration = Duration::from_secs(2);

/// One way of telling that a background program is ready.
#[async_trait]
pub trait Readiness: Send + Sync {
    /// Whether `process` is ready now.
    async fn holds(&self, process: &dyn RunningProcess) -> bool;
}

/// The readiness `ready` names, with its value rendered as `written`; `transport` sends a url's
/// GET. A port that is not one, a url that is not absolute, or a url with no transport to ask it
/// is an error saying so.
pub fn readiness(
    ready: &Ready,
    written: String,
    transport: Option<&Arc<dyn Transport>>,
) -> Result<Box<dyn Readiness>, String> {
    match ready {
        Ready::Port(_) => port(&written).map(|port| Box::new(Listening(port)) as Box<dyn Readiness>),
        Ready::Url(_) => {
            let uri = url(&written)?;
            let transport = transport.ok_or("a `ready.url` needs an HTTP transport, and this run has none")?;
            Ok(Box::new(Answering { uri, transport: Arc::clone(transport) }))
        }
        Ready::Log(_) => Ok(Box::new(Logged(written))),
    }
}

/// `written` as a port from 1 to 65535.
fn port(written: &str) -> Result<u16, String> {
    written
        .trim()
        .parse()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| format!("`ready.port` is `{written}`, which is not a port from 1 to 65535"))
}

/// `written` as an absolute `http` or `https` url.
fn url(written: &str) -> Result<Uri, String> {
    let uri: Uri = written.parse().map_err(|_| format!("`ready.url` is `{written}`, which is not a url"))?;
    let web = matches!(uri.scheme_str(), Some("http" | "https")) && uri.authority().is_some();
    web.then_some(uri).ok_or_else(|| format!("`ready.url` is `{written}`; write an absolute http or https url"))
}

/// `ready.port`: something accepts a connection on this localhost port.
struct Listening(u16);

#[async_trait]
impl Readiness for Listening {
    async fn holds(&self, process: &dyn RunningProcess) -> bool {
        process.listening(self.0).await
    }
}

/// `ready.url`: a GET of this url through the run's transport answers 2xx.
struct Answering {
    uri: Uri,
    transport: Arc<dyn Transport>,
}

#[async_trait]
impl Readiness for Answering {
    async fn holds(&self, _process: &dyn RunningProcess) -> bool {
        let get = RenderedRequest::new(Method::GET, self.uri.clone());
        let asked = tokio::time::timeout(ASK, self.transport.send(get, &SendContext::default())).await;
        matches!(asked, Ok(Ok(exchange)) if exchange.response.status.is_success())
    }
}

/// `ready.log`: this text shows up in what it wrote to stdout or stderr.
struct Logged(String);

#[async_trait]
impl Readiness for Logged {
    async fn holds(&self, process: &dyn RunningProcess) -> bool {
        let output = process.so_far();
        let text = self.0.as_bytes();
        [&output.stdout, &output.stderr]
            .iter()
            .any(|stream| text.is_empty() || stream.windows(text.len()).any(|at| at == text))
    }
}

#[cfg(test)]
#[path = "ready_tests.rs"]
mod tests;
