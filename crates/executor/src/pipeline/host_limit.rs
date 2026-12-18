use std::collections::HashMap;
use std::sync::Arc;

use http::Uri;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tower::{Service, ServiceExt};
use vc_interfaces::TransportError;

use super::{Call, HasHead, Hop};

/// A request for a host's semaphore, with where to send it.
type Ask = (String, oneshot::Sender<Arc<Semaphore>>);

/// The per-host semaphores of one run (`defaults.perHost`).
///
/// One actor task owns the map from host to semaphore and hands each caller the host's
/// `Arc<Semaphore>`, created on first use; callers acquire permits themselves, outside the actor,
/// so the actor only does a map lookup per request. Clones talk to the same actor. The map is
/// bounded by the distinct hosts a run talks to, and is dropped with the run's last handle.
#[derive(Clone, Debug)]
pub struct HostLimits {
    asks: mpsc::UnboundedSender<Ask>,
}

impl HostLimits {
    /// Starts the actor on the current tokio runtime; each host gets `per_host` permits (at
    /// least one).
    #[must_use]
    pub fn spawn(per_host: usize) -> Self {
        let (asks, mut queue) = mpsc::unbounded_channel::<Ask>();
        let permits = per_host.max(1);
        tokio::spawn(async move {
            let mut hosts: HashMap<String, Arc<Semaphore>> = HashMap::new();
            while let Some((host, reply)) = queue.recv().await {
                let semaphore = hosts.entry(host).or_insert_with(|| Arc::new(Semaphore::new(permits)));
                let _ = reply.send(Arc::clone(semaphore));
            }
        });
        Self { asks }
    }

    /// The semaphore for `host`; `None` once the actor has stopped.
    async fn semaphore(&self, host: String) -> Option<Arc<Semaphore>> {
        let (reply, answer) = oneshot::channel();
        self.asks.send((host, reply)).ok()?;
        answer.await.ok()
    }

    /// One of the plugin `plugin`'s permits, held while a score asks it (D1407): keyed as an
    /// executor plugin's `vc-plugin://<plugin>/…` address is, so both share the plugin's limit.
    /// `None` once the actor has stopped.
    pub(crate) async fn permit(&self, plugin: &str) -> Option<OwnedSemaphorePermit> {
        let semaphore = self.semaphore(plugin_key(plugin)).await?;
        semaphore.acquire_owned().await.ok()
    }
}

/// Holds one of the target host's permits for the whole attempt.
#[derive(Clone, Debug)]
pub struct HostLimit<S> {
    inner: S,
    limits: HostLimits,
}

impl<S> HostLimit<S> {
    /// Limits attempts sent through `inner` by `limits`.
    pub const fn new(inner: S, limits: HostLimits) -> Self {
        Self { inner, limits }
    }
}

impl<S: Hop> Service<Call> for HostLimit<S> {
    ready_service!(S::Response, TransportError);

    #[expect(
        clippy::significant_drop_tightening,
        reason = "the permit is held for the whole attempt, then handed to the reply (D420)"
    )]
    fn call(&mut self, call: Call) -> Self::Future {
        let (inner, limits) = (self.inner.clone(), self.limits.clone());
        Box::pin(async move {
            let stopped = || TransportError::Protocol { reason: "the per-host limiter has stopped".to_owned() };
            let semaphore = limits.semaphore(host_key(&call.request.uri)).await.ok_or_else(stopped)?;
            let permit = semaphore.acquire_owned().await.map_err(|_| stopped())?;
            let mut reply = inner.oneshot(call).await?;
            reply.hold(permit);
            Ok(reply)
        })
    }
}

/// `host:port` in lower case, with the scheme's default port when none is given.
fn host_key(uri: &Uri) -> String {
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    let default = if uri.scheme_str() == Some("https") { 443 } else { 80 };
    let port = uri.port_u16().unwrap_or(default);
    format!("{host}:{port}")
}

/// The key of the plugin `plugin`'s permits: its `vc-plugin://` address's.
fn plugin_key(plugin: &str) -> String {
    format!("{}:80", plugin.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use http::Uri;

    use super::{HostLimits, host_key, plugin_key};

    #[test]
    fn a_plugin_is_keyed_as_its_executor_address_is() {
        assert_eq!(plugin_key("kv"), host_key(&Uri::from_static("vc-plugin://kv/kv")));
        assert_eq!(plugin_key("Toxicity"), host_key(&Uri::from_static("vc-plugin://toxicity/x")));
    }

    #[tokio::test]
    async fn a_plugin_permit_is_held_until_dropped() {
        let limits = HostLimits::spawn(1);
        let held = limits.permit("toxicity").await.expect("a permit");
        let waited = tokio::time::timeout(Duration::from_millis(50), limits.permit("toxicity")).await.is_err();
        assert!(waited, "the second waits while the first is held");
        assert!(limits.permit("other").await.is_some(), "another plugin has its own permits");
        drop(held);
        assert!(limits.permit("toxicity").await.is_some());
    }

    #[test]
    fn keys_by_lower_case_host_and_port_with_scheme_defaults() {
        assert_eq!(host_key(&Uri::from_static("http://API.test/x")), "api.test:80");
        assert_eq!(host_key(&Uri::from_static("https://api.test/x")), "api.test:443");
        assert_eq!(host_key(&Uri::from_static("https://api.test:8443/")), "api.test:8443");
    }
}
