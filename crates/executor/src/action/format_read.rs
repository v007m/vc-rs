//! Reading a 2xx answer through its format plugin (D1432, D1434, D1436, D1437): the response sent as
//! `format/read` params under a permit of the plugin's own per-host limit, and the answer put
//! in `response.ai`, priced as a built-in format's is. Every failure is judged as V5143 is.

use std::sync::Arc;

use serde_json::Value;
use vc_diagnostics::Code;
use vc_interfaces::CALL_DEADLINE;
use vc_model::{Api, Exchange, Failure};

use super::ai::ai_value;
use crate::ai::{
    AiAnswer, AiStreamed, FORMAT_READ, FormatPlugin, Pricing, add_speed, format_answer, format_params, format_response,
};
use crate::{ActionCx, HostLimits, PipelineParts, Redactor};

/// What reading one answer gave: the answer, or why there is none.
pub type FormatRead = Result<ReadAnswer, Failure>;

/// The answer a format plugin read, and its cost in picodollars when it is priced.
#[derive(Clone, Debug)]
pub struct ReadAnswer {
    pub answer: AiAnswer,
    pub cost: Option<u64>,
}

/// Reads an api's answers with its format plugin.
#[derive(Clone, Debug)]
pub struct FormatReader {
    plugin: FormatPlugin,
    format: String,
    pricing: Option<Pricing>,
    limits: HostLimits,
    redactor: Arc<Redactor>,
}

/// The reader of `api`'s answers when a plugin reads its format, from the run's `parts`.
///
/// # Errors
///
/// V5118 when the plugin cannot read (so the call is never sent), or V5143 when the api
/// `streams`: a format plugin reads whole bodies only.
pub fn reader(
    parts: &PipelineParts,
    (cx, api, streams): (&ActionCx, &Api, bool),
    pricing: Option<Pricing>,
) -> Result<Option<FormatReader>, Failure> {
    let Some(added) = api.ai.as_ref().and_then(|spec| spec.plugin.as_ref()) else { return Ok(None) };
    let plugin = parts.formats.get((&added.name, &added.plugin))?.clone();
    if streams {
        let message = format!("`ai.format: {}` reads whole bodies; a format plugin cannot read a stream", added.name);
        return Err(Failure::new(message).with_code(Code::V5143.to_string()));
    }
    let (limits, redactor) = (parts.limits.clone(), Arc::clone(&cx.redactor));
    Ok(Some(FormatReader { plugin, format: added.name.clone(), pricing, limits, redactor }))
}

impl FormatReader {
    /// The plugin's integrity in `vibranium.lock`.
    pub fn integrity(&self) -> &str {
        self.plugin.integrity()
    }

    /// The answer in `root`, a 2xx response root, as the plugin reads it.
    pub async fn read(&self, root: &Value) -> FormatRead {
        let id = self.plugin.host().manifest().id.clone();
        let response = format_response(root, (&id, &self.redactor))?;
        let response = if self.plugin.is_redacted() { self.redactor.masked(response).await } else { response };
        let result = self.called(format_params(&self.format, &response)?).await?;
        let answer = format_answer((&self.format, &id), &result)?;
        let cost = self.pricing.as_ref().and_then(|pricing| pricing.cost(&answer));
        Ok(ReadAnswer { answer, cost })
    }

    /// The plugin's answer to `params`, holding a permit of its own limit (D1406).
    async fn called(&self, params: Value) -> Result<Value, Failure> {
        let host = self.plugin.host();
        let id = &host.manifest().id;
        let Some(permit) = self.limits.permit(id).await else {
            let message = format!("plugin `{id}` could not start: the per-host limiter has stopped");
            return Err(Failure::new(message).with_code(Code::V5118.to_string()));
        };
        let answer = host.call(FORMAT_READ, params, CALL_DEADLINE).await;
        drop(permit);
        answer.map_err(|error| Failure::new(error.to_string()).with_code(error.code().to_string()))
    }
}

impl ReadAnswer {
    /// Puts the answer in `root` as `response.ai`, with the rate its output tokens give over
    /// `exchange`'s time.
    pub fn dress(&self, root: &mut Value, exchange: &Exchange) {
        let streamed = AiStreamed { answer: self.answer.clone(), marks: Vec::new() };
        add_speed(root, exchange, Some(&streamed));
        if let Some(object) = root.as_object_mut() {
            drop(object.insert("ai".to_owned(), ai_value(&self.answer, (self.cost, Value::Null))));
        }
    }
}

#[cfg(test)]
#[path = "format_read_tests.rs"]
mod tests;
