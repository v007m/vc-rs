//! `vc alerts test --dry-run`: what the sample notice would post to each channel, with the
//! settings as written. It reads no secret, builds no transport and sends nothing (D981).

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use vc_adapter_notifiers::NotifierRegistry;
use vc_interfaces::{Notice, NotifierFactory, SendContext, Transport, TransportError};
use vc_model::{AlertChannel, Exchange, Namespace, RenderedRequest, TemplateValue};
use vc_template::{PipeRegistry, Renderer};

use crate::alerts::in_profiles;
use crate::restricted::{Read, Restricted};
use crate::{CallRequest, Engine, EngineError, ExplainRequest};

/// What the sample would post to one channel.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct AlertPreview {
    /// The rule's place in `alerts`, counting from 1.
    pub rule: usize,
    /// The channel kind: `slack`, `webhook`, …
    pub channel: String,
    /// Where it would post: the `url` setting as written, or the channel's default.
    pub endpoint: String,
    /// The JSON it would post; `Null` when the channel's settings were refused.
    pub body: Value,
    /// Why the channel could not preview, `None` when it could.
    pub error: Option<String>,
}

/// A transport the preview hands the standard channels: it is never asked to send.
struct Offline;

#[async_trait]
impl Transport for Offline {
    async fn send(&self, _: RenderedRequest, _: &SendContext) -> Result<Exchange, TransportError> {
        Err(TransportError::InvalidRequest { reason: "a dry run sends nothing".to_owned() })
    }
}

impl Engine {
    /// What a sample notice, titled `[test]`, would post to every channel of every alert rule
    /// whose `profiles` match `request`'s, with each channel's settings as written. Empty when
    /// no rule matches.
    ///
    /// # Errors
    ///
    /// The errors of loading the project.
    pub fn preview_alerts(&self, request: &ExplainRequest) -> Result<Vec<AlertPreview>, EngineError> {
        let call = CallRequest { profiles: request.profiles.clone(), sets: request.sets.clone(), ..Default::default() };
        let prepared = self.adhoc(&call)?;
        let program = &prepared.program;
        let notice = self.sample(program, &prepared.names);
        let factory: Arc<dyn NotifierFactory> =
            self.notifiers.clone().unwrap_or_else(|| Arc::new(NotifierRegistry::standard(Arc::new(Offline))));
        let previewer = Previewer { factory: factory.as_ref(), notice: &notice };
        let rules = program.config.alerts.iter().enumerate().filter(|(_, rule)| in_profiles(rule, &notice.summary));
        let channels = rules.flat_map(|(index, rule)| rule.notify.iter().map(move |channel| (index + 1, channel)));
        Ok(channels.map(|(number, channel)| previewer.channel(number, channel)).collect())
    }
}

/// The factory and the notice a preview is of.
struct Previewer<'a> {
    factory: &'a dyn NotifierFactory,
    notice: &'a Notice,
}

impl Previewer<'_> {
    /// What the notice would post to `channel`, the `number`th rule's.
    fn channel(&self, number: usize, channel: &AlertChannel) -> AlertPreview {
        let shown = written(&channel.settings).and_then(|settings| {
            self.factory.preview(&channel.kind, &settings, self.notice).map_err(|e| e.to_string())
        });
        let (endpoint, body, error) = match shown {
            Ok(found) => (found["endpoint"].as_str().unwrap_or("no `url` set").to_owned(), found["body"].clone(), None),
            Err(error) => (String::new(), Value::Null, Some(error)),
        };
        AlertPreview { rule: number, channel: channel.kind.clone(), endpoint, body, error }
    }
}

/// `settings` as JSON with each `${secret.NAME}` and `${env.NAME}` left as the text written,
/// so nothing is read.
fn written(settings: &TemplateValue) -> Result<Value, String> {
    let as_text = |namespace: &'static str| -> Read<'static> {
        Box::new(move |name| Ok(Value::String(format!("${{{namespace}.{name}}}"))))
    };
    let reads = vec![(Namespace::Secret, as_text("secret")), (Namespace::Env, as_text("env"))];
    let restricted = Restricted { reads, only: "alert settings read only `${secret.…}` and `${env.…}`" };
    Renderer::new(&PipeRegistry::builtin(), &restricted).value(settings).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "alert_preview_tests.rs"]
mod tests;
