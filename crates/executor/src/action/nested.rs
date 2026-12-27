//! A call a model score makes from inside the call it scores (D1233, D1235): to its judge or
//! embeddings api, rendered in that api's isolated scope with `prompt` bound (D1234), and sent
//! through the pipeline with the api's own auth, retry, timeout, hooks, host limit and pricing.

use std::sync::Arc;

use serde_json::Value;
use vc_diagnostics::Code;
use vc_model::{Action, ActionId, ActionKind, Api, ApiId, Failure, Program, RenderedRequest};

use super::super::format_read::FormatReader;
use super::{CallExecutor, Ready};
use crate::score::ModelScoring;
use crate::{ActionCx, AiAnswer, AiFormat, HostLimits, Redactor, Render};

/// What a model score's calls are sent with: the run's context, the call executor's parts and
/// runtimes, and the action scored, whose `$file` bodies a nested request may read.
#[derive(Clone)]
pub struct Nested {
    cx: Arc<ActionCx>,
    calls: CallExecutor,
    action: ActionId,
}

/// What a judge or embeddings api answered.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Reply {
    /// The answer as its `ai` format reads it, logprobs and vectors included (D1274).
    pub answer: AiAnswer,
    /// What it cost, in picodollars; `None` when it has no price.
    pub cost: Option<u64>,
    /// The request body's `model`, for an answer that names none.
    pub sent_model: Option<String>,
}

/// A call to a model score's api, rendered and ready to send.
pub struct Prepared {
    api: ApiId,
    ready: Ready,
    sent_model: Option<String>,
}

impl Prepared {
    /// The request as rendered, before auth and hooks: what keys its verdict (D1245).
    #[must_use]
    pub const fn request(&self) -> &RenderedRequest {
        &self.ready.call.request
    }

    /// The lock integrity of the format plugin reading its answer; `None` when the api's
    /// format is a built-in. A verdict's key holds it (D1439).
    #[must_use]
    pub fn integrity(&self) -> Option<&str> {
        self.ready.trip.reader().map(FormatReader::integrity)
    }
}

impl Nested {
    /// Sends the model calls of the call `action` makes, with `calls`, in the run `cx` shares.
    pub(super) const fn new(cx: Arc<ActionCx>, calls: CallExecutor, action: ActionId) -> Self {
        Self { cx, calls, action }
    }

    /// The run's model scoring; `None` when the host set none up.
    pub const fn scoring(&self) -> Option<&ModelScoring> {
        self.calls.parts.models.as_ref()
    }

    /// The program.
    pub fn program(&self) -> &Program {
        &self.cx.program
    }

    /// The `ai` format of the api the scored call calls; `None` for another action, or an api
    /// without `ai`.
    pub fn format(&self) -> Option<Arc<dyn AiFormat>> {
        let action = self.cx.action(self.action)?;
        let ActionKind::Call(api) = &action.kind else { return None };
        self.calls.runtimes.format(self.cx.program.apis.get(api)?)
    }

    /// The run's redactor.
    pub fn redactor(&self) -> &Redactor {
        &self.cx.redactor
    }

    /// The run's redactor, shared.
    pub(crate) fn shared_redactor(&self) -> Arc<Redactor> {
        Arc::clone(&self.cx.redactor)
    }

    /// The run's per-host limits, which a plugin score's permit is held from (D1407).
    pub(crate) const fn limits(&self) -> &HostLimits {
        &self.calls.parts.limits
    }

    /// The full ID of `api`: `judges#strict`.
    pub fn label(&self, api: ApiId) -> String {
        self.cx.program.str(api.sym()).unwrap_or("?").to_owned()
    }

    /// The call to `api` asking `prompt`, rendered in the api's own scope and ready to send.
    ///
    /// # Errors
    ///
    /// Why it cannot be sent, naming the api: the request did not render.
    pub fn prepare(&self, api: ApiId, prompt: Value) -> Result<Prepared, String> {
        let (ready, sent_model) = self.ready(api, prompt).map_err(|failure| self.named(api, &failure.message))?;
        Ok(Prepared { api, ready, sent_model })
    }

    /// What the api of `prepared` answers.
    ///
    /// # Errors
    ///
    /// Why there is no answer, naming the api: the request did not send, the api answered
    /// other than 2xx, or its answer does not fit its format (V5143).
    pub async fn send(&self, prepared: Prepared) -> Result<Reply, String> {
        let Prepared { api, ready: Ready { call, trip, runtime, pricing }, sent_model } = prepared;
        let sent = trip.send(call).await.map_err(|failure| self.named(api, &failure.message))?;
        let status = runtime.status(&sent.exchange);
        if !(200..300).contains(&status) {
            return Err(self.named(api, &format!("it answered {status}")));
        }
        let read = |read: Result<&AiAnswer, &Failure>| read.cloned().map_err(plugin_failed);
        let answer = sent.answered().map_or_else(|| self.answer(api, &sent.response(&*runtime)), read);
        let answer = answer.map_err(|why| self.named(api, &why))?;
        let cost = pricing.and_then(|pricing| pricing.cost(&answer));
        Ok(Reply { answer, cost, sent_model })
    }

    /// `why`, after the full ID of `api`.
    fn named(&self, api: ApiId, why: &str) -> String {
        format!("`{}`: {why}", self.label(api))
    }

    /// The call to `id` ready to send, and the `model` its body names.
    fn ready(&self, id: ApiId, prompt: Value) -> Result<(Ready, Option<String>), Failure> {
        let api = self.api(id)?;
        let action = Action::new(ActionKind::Call(id), api.span);
        let mut render = Render::isolated(&self.cx, api, prompt);
        let ready = self.calls.ready(&self.cx, &mut render, (self.action, &action, api, None))?;
        let body: Option<Value> = serde_json::from_slice(&ready.call.request.body).ok();
        let model = body.as_ref().and_then(|body| body.get("model")).and_then(Value::as_str).map(str::to_owned);
        Ok((ready, model))
    }

    /// The answer `id`'s format reads in `response`, the root its runtime read.
    fn answer(&self, id: ApiId, response: &Value) -> Result<AiAnswer, String> {
        let api = self.api(id).map_err(|failure| failure.message)?;
        match self.calls.runtimes.answer(api, response) {
            Some(Ok(answer)) => Ok(answer),
            Some(Err(mismatch)) => Err(format!("{}: the answer does not fit its `ai.format`: {mismatch}", Code::V5143)),
            None => Err("it has no `ai` block".to_owned()),
        }
    }

    fn api(&self, id: ApiId) -> Result<&Api, Failure> {
        self.cx.program.apis.get(&id).ok_or_else(|| Failure::new("the score's api is not in the program"))
    }
}

/// Why a format plugin could not read a nested call's answer, with its code first.
fn plugin_failed(failure: &Failure) -> String {
    failure.code.as_ref().map_or_else(|| failure.message.clone(), |code| format!("{code}: {}", failure.message))
}
