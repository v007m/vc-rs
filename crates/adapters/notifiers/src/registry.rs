//! The channel kinds by name (D106), each a [`Payload`] posted through one transport.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use http::Uri;
use serde_json::{Map, Value, json};
use vc_interfaces::{Notice, Notifier, NotifierFactory, NotifyError, Transport};

use crate::channels::{PagerDuty, Slack, Teams, Webhook};
use crate::post::HttpNotifier;

/// One channel kind: where its settings say to post, and the JSON it posts.
pub trait Payload: Send + Sync {
    /// The URL to post to, from the channel's settings.
    ///
    /// # Errors
    ///
    /// Why the settings are not usable, naming keys but never their values.
    fn endpoint(&self, settings: &Map<String, Value>) -> Result<Uri, String>;

    /// A value this channel accepts for its setting `key`, for a check to stand in for a setting
    /// written as a template: a placeholder URL for `url`, any text otherwise.
    fn stand_in(&self, key: &str) -> Value {
        Value::String(if key == "url" { "https://example.invalid/hook" } else { "stand-in" }.to_owned())
    }

    /// Where the channel posts when its settings give no `url`, as a person reads it; none by
    /// default.
    fn default_endpoint(&self) -> Option<&'static str> {
        None
    }

    /// The JSON body announcing `notice`.
    fn body(&self, notice: &Notice, settings: &Map<String, Value>) -> Value;

    /// A second body to post once the first was taken, such as the resolve that closes a
    /// sample's incident; none by default.
    fn then(&self, _notice: &Notice, _settings: &Map<String, Value>) -> Option<Value> {
        None
    }
}

/// Every channel kind by the key a `notify` entry gives it, posting through one transport.
#[derive(Clone)]
pub struct NotifierRegistry {
    transport: Arc<dyn Transport>,
    by_channel: BTreeMap<String, Arc<dyn Payload>>,
}

impl NotifierRegistry {
    /// No channels, posting through `transport`.
    #[must_use]
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport, by_channel: BTreeMap::new() }
    }

    /// The standard channels, posting through `transport`.
    #[must_use]
    pub fn standard(transport: Arc<dyn Transport>) -> Self {
        standard()
            .into_iter()
            .fold(Self::new(transport), |registry, (channel, payload)| registry.with(channel, payload))
    }

    /// The names of the standard channels, sorted, for a check that sends nothing.
    #[must_use]
    pub fn standard_channels() -> Vec<String> {
        let mut channels = standard().map(|(channel, _)| channel.to_owned()).to_vec();
        channels.sort_unstable();
        channels
    }

    /// These channels, with `channel` added or replaced.
    #[must_use]
    pub fn with(mut self, channel: &str, payload: Arc<dyn Payload>) -> Self {
        self.by_channel.insert(channel.to_owned(), payload);
        self
    }
}

/// A channel kind's name and its payload.
type Channel = (&'static str, Arc<dyn Payload>);

/// Each standard channel kind and its payload.
fn standard() -> [Channel; 4] {
    [
        ("webhook", Arc::new(Webhook)),
        ("slack", Arc::new(Slack)),
        ("teams", Arc::new(Teams)),
        ("pagerduty", Arc::new(PagerDuty)),
    ]
}

impl fmt::Debug for NotifierRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.by_channel.keys()).finish()
    }
}

impl NotifierFactory for NotifierRegistry {
    fn channels(&self) -> Vec<String> {
        self.by_channel.keys().cloned().collect()
    }

    fn create(&self, channel: &str, settings: &Value) -> Result<Box<dyn Notifier>, NotifyError> {
        let unknown = || NotifyError::Unknown { channel: channel.to_owned(), known: self.channels().join(", ") };
        let payload = self.by_channel.get(channel).ok_or_else(unknown)?;
        let refused = |reason: String| NotifyError::Settings { channel: channel.to_owned(), reason };
        let settings = settings.as_object().ok_or_else(|| refused("needs a mapping".to_owned()))?;
        let url = payload.endpoint(settings).map_err(refused)?;
        Ok(Box::new(HttpNotifier {
            channel: channel.to_owned(),
            url,
            settings: settings.clone(),
            payload: Arc::clone(payload),
            transport: Arc::clone(&self.transport),
        }))
    }

    fn preview(&self, channel: &str, settings: &Value, notice: &Notice) -> Result<Value, NotifyError> {
        let unknown = || NotifyError::Unknown { channel: channel.to_owned(), known: self.channels().join(", ") };
        let payload = self.by_channel.get(channel).ok_or_else(unknown)?;
        let refused = || NotifyError::Settings { channel: channel.to_owned(), reason: "needs a mapping".to_owned() };
        let settings = settings.as_object().ok_or_else(refused)?;
        let written = settings.get("url").and_then(Value::as_str).map(str::to_owned);
        let endpoint = written.or_else(|| payload.default_endpoint().map(str::to_owned));
        Ok(json!({"endpoint": endpoint, "body": payload.body(notice, settings)}))
    }

    fn stand_in(&self, channel: &str, key: &str) -> Value {
        self.by_channel
            .get(channel)
            .map_or_else(|| Value::String("stand-in".to_owned()), |payload| payload.stand_in(key))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
