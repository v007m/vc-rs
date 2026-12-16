//! `PluginTransport` (D1166): the run's transport, with a call to an executor plugin's api type
//! (`vc-plugin://<plugin>/<type>`) sent to that plugin's `executor/send` and its answer read as
//! the response. Every other request goes to the transport it wraps.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::time::Instant;
use vc_interfaces::{PluginError, PluginHost, Secrets, SendContext, Transport, TransportError};
use vc_model::{ConnectionInfo, Exchange, RenderedRequest, Timing};

use crate::answer;

/// The method a plugin call is sent as.
pub const SEND_METHOD: &str = "executor/send";

/// How much longer than the attempt's timeout the host waits for an answer, so the pipeline's
/// timeout (V5104) fires first and drops the call.
const GRACE: Duration = Duration::from_secs(1);

/// A run's transport with its executor plugins in front of it.
pub struct PluginTransport {
    inner: Arc<dyn Transport>,
    hosts: BTreeMap<String, Arc<dyn PluginHost>>,
    unusable: BTreeMap<String, String>,
    secrets: Secrets,
}

impl PluginTransport {
    /// `inner` with no plugins yet; `secrets` are the run's, each one a plugin is not granted
    /// refused in its calls (V5142).
    #[must_use]
    pub fn new(inner: Arc<dyn Transport>, secrets: Secrets) -> Self {
        Self { inner, hosts: BTreeMap::new(), unusable: BTreeMap::new(), secrets }
    }

    /// Sends the calls to `host`'s types to it, keyed by its manifest's ID.
    #[must_use]
    pub fn with(mut self, host: Arc<dyn PluginHost>) -> Self {
        self.hosts.insert(host.manifest().id.clone(), host);
        self
    }

    /// Fails each call to plugin `id`'s types with `reason` (V5118).
    #[must_use]
    pub fn unusable(mut self, (id, reason): (&str, &str)) -> Self {
        self.unusable.insert(id.to_owned(), reason.to_owned());
        self
    }

    /// The plugin `plugin`; otherwise why there is none (V5118).
    fn host(&self, plugin: &str) -> Result<&Arc<dyn PluginHost>, TransportError> {
        let why = |reason: &str| {
            TransportError::Plugin(PluginError::Start { plugin: plugin.to_owned(), reason: reason.to_owned() })
        };
        if let Some(reason) = self.unusable.get(plugin) {
            return Err(why(reason));
        }
        self.hosts.get(plugin).ok_or_else(|| why("no executor plugin of that ID is ready in this run"))
    }

    async fn call(&self, request: RenderedRequest, ctx: &SendContext) -> Result<Exchange, TransportError> {
        let plugin = request.plugin_target().map(|(plugin, _)| plugin.to_owned()).unwrap_or_default();
        let host = self.host(&plugin)?;
        let envelope = envelope(&request)?;
        answer::granted(&envelope, (&plugin, &host.manifest().permissions.secrets), &self.secrets)?;
        let attempt = attempt(&envelope);
        let started = Instant::now();
        let answered =
            host.call(SEND_METHOD, envelope, attempt + GRACE).await.map_err(|error| failed(error, attempt))?;
        let response = answer::response(&plugin, answered, ctx.body_limit)?;
        let total = started.elapsed();
        let timing = Timing { first_byte: total, total, ..Timing::default() };
        Ok(Exchange { request, response, timing, connection: ConnectionInfo::default(), messages: Vec::new() })
    }
}

impl fmt::Debug for PluginTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginTransport")
            .field("hosts", &self.hosts.keys())
            .field("unusable", &self.unusable.keys())
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Transport for PluginTransport {
    async fn send(&self, request: RenderedRequest, ctx: &SendContext) -> Result<Exchange, TransportError> {
        if request.plugin_target().is_none() {
            return self.inner.send(request, ctx).await;
        }
        self.call(request, ctx).await
    }
}

/// The `executor/send` envelope the executor wrote as the request's body.
fn envelope(request: &RenderedRequest) -> Result<Value, TransportError> {
    let invalid = || TransportError::InvalidRequest { reason: "a plugin call's body is not a JSON object".to_owned() };
    match serde_json::from_slice(&request.body) {
        Ok(envelope @ Value::Object(_)) => Ok(envelope),
        _ => Err(invalid()),
    }
}

/// The attempt's timeout the envelope carries, or the plugin call deadline when it has none.
fn attempt(envelope: &Value) -> Duration {
    envelope.get("timeoutMs").and_then(Value::as_u64).map_or(vc_interfaces::CALL_DEADLINE, Duration::from_millis)
}

/// A plugin's failure as the transport's: a call it did not answer in time is a timeout (V5104).
fn failed(error: PluginError, attempt: Duration) -> TransportError {
    match error {
        PluginError::Deadline { .. } => TransportError::Timeout { after: attempt },
        other => TransportError::Plugin(other),
    }
}

#[cfg(test)]
#[path = "executor_tests.rs"]
mod tests;
