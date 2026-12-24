//! One call's way through the pipeline and its hooks: `beforeRequest` hooks on each attempt,
//! `afterResponse` hooks on the exchange, `poll`, a stream's open and the checks with their
//! custom functions.

use std::sync::Arc;

use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::{self, Instant};
use tower::ServiceExt;
use vc_diagnostics::Code;
use vc_interfaces::TransportError;
use vc_model::{Check, CheckKind, CheckResult, Exchange, Failure, HookRef, Poll, RequestHooks, Transcript};

use super::call::Nested;
use super::call::{bound, subject};
use super::format_read::{FormatRead, FormatReader};
use super::hooks::{self, HookBridge, HookStage};
use super::protocol::ProtocolRuntime;
use super::request;
use crate::check::{self, Judge, MatcherRegistry, Subject};
use crate::score::Pending;
use crate::{
    ActionReport, AiAnswer, Call, ExchangeNote, LoopReport, Opening, PendingCleanup, Pipeline, PipelineParts, Render,
    StreamPipeline,
};

/// A call's pipeline, with its api's hooks set, the matchers that judge it, and its api type's
/// runtime, which reads its response.
pub struct Flight {
    pipeline: Pipeline,
    streams: Option<StreamPipeline>,
    bridge: HookBridge,
    after: Vec<HookRef>,
    refused: Option<watch::Receiver<Option<Failure>>>,
    matchers: Arc<MatcherRegistry>,
    runtime: Arc<dyn ProtocolRuntime>,
    named: Option<Named>,
    nested: Option<Nested>,
    reader: Option<FormatReader>,
}

/// A call's checks once judged, and the warnings its model scores raised (V5149).
pub struct Checked {
    /// The checks, masked.
    pub checks: Vec<CheckResult>,
    /// The warnings, not yet masked.
    pub warnings: Vec<Failure>,
}

/// What a request timeout names (D848): the api, and how many attempts `http.retry` allows.
struct Named {
    api: String,
    tries: u32,
}

/// Why a call stopped before its checks: the failure, and the exchanges it got until then,
/// which its events still show; a looped call's, with what its conversation held.
pub struct Halted {
    failure: Failure,
    exchanges: Vec<Exchange>,
    conversed: Option<Box<Conversed>>,
}

/// What a call answered: its exchange and, for a stream call, its `response.exchange` items and
/// the checks its exchange made (V5130, V5131); for a looped call, the last model turn's, and
/// the conversation before it.
pub struct Answer {
    /// The exchange: the response and, for a stream call, its messages.
    pub exchange: Exchange,
    /// `response.exchange`, for a stream call (D380).
    pub items: Option<Vec<Value>>,
    /// The checks the stream's exchange made.
    pub checks: Vec<CheckResult>,
    /// A looped call's conversation (D1349); `None` for any other call.
    pub conversed: Option<Box<Conversed>>,
    /// What its format plugin read in a 2xx response (D1432); `None` when none read it.
    pub read: Option<Box<FormatRead>>,
}

/// What a looped call's conversation held besides its last turn (D1355, D1363).
#[derive(Clone, Debug)]
pub struct Conversed {
    /// The exchanges before the last turn's, in order: earlier turns and `call:` tools.
    pub earlier: Vec<Exchange>,
    /// One note per exchange, the earlier ones then the last's.
    pub notes: Vec<ExchangeNote>,
    /// The whole conversation's `response.ai`, in place of the last turn's own.
    pub ai: Value,
    /// Its turns and tools.
    pub transcript: Transcript,
    /// The warnings it raised (V5154, V5155), not yet masked.
    pub warnings: Vec<Failure>,
    /// The cleanups its `call:` tools registered that no sink took (D1359).
    pub cleanups: Vec<PendingCleanup>,
}

impl Answer {
    /// The `response` root: as `runtime` reads the exchange, with the answer its format plugin
    /// read, its `exchange` items, and a looped call's whole-conversation `ai`.
    pub fn response(&self, runtime: &dyn ProtocolRuntime) -> Value {
        let mut response = runtime.response(&self.exchange);
        if let Some(Ok(read)) = self.read.as_deref() {
            read.dress(&mut response, &self.exchange);
        }
        if let (Some(items), Some(root)) = (&self.items, response.as_object_mut()) {
            drop(root.insert("exchange".to_owned(), Value::Array(items.clone())));
        }
        if let (Some(conversed), Some(root)) = (&self.conversed, response.as_object_mut()) {
            drop(root.insert("ai".to_owned(), conversed.ai.clone()));
        }
        response
    }

    /// What `response` holds that holds back the api's saves and cleanup: why its format
    /// plugin could not read it, else what `runtime` finds.
    ///
    /// # Errors
    ///
    /// The format plugin's failure (V5118, V5119, V5142, V5143, V5158), or the runtime's.
    pub fn errors(&self, runtime: &dyn ProtocolRuntime, response: &Value) -> Result<Vec<Value>, Failure> {
        match self.read.as_deref() {
            Some(Err(failure)) => Err(failure.clone()),
            _ => runtime.errors(response),
        }
    }

    /// The answer its format plugin read, or why it could not; `None` when no plugin read it.
    pub fn answered(&self) -> Option<Result<&AiAnswer, &Failure>> {
        self.read.as_deref().map(|read| read.as_ref().map(|read| &read.answer))
    }
}

impl From<Exchange> for Answer {
    fn from(exchange: Exchange) -> Self {
        Self { exchange, items: None, checks: Vec::new(), conversed: None, read: None }
    }
}

impl From<Failure> for Halted {
    fn from(failure: Failure) -> Self {
        Self { failure, exchanges: Vec::new(), conversed: None }
    }
}

impl Halted {
    /// `failure`, after `exchange` was made.
    pub fn with(failure: Failure, exchange: Exchange) -> Self {
        Self { failure, exchanges: vec![exchange], conversed: None }
    }

    /// A looped call's `failure`, after what its conversation held: its `earlier` exchanges are
    /// all of them.
    pub fn conversed(failure: Failure, conversed: Conversed) -> Self {
        Self { failure, exchanges: Vec::new(), conversed: Some(Box::new(conversed)) }
    }

    /// The failure and the exchanges made until it.
    pub fn into_parts(self) -> (Failure, Vec<Exchange>) {
        (self.failure, self.exchanges)
    }

    /// The failed call's report, with the exchanges it got and a looped call's notes, transcript
    /// and warnings.
    pub fn report(self) -> ActionReport {
        let report = ActionReport::failed(self.failure);
        let Some(conversed) = self.conversed else { return ActionReport { exchanges: self.exchanges, ..report } };
        let Conversed { mut earlier, notes, transcript, warnings, cleanups, .. } = *conversed;
        earlier.extend(self.exchanges);
        let looped = Some(Box::new(LoopReport::new(notes, transcript)));
        ActionReport { exchanges: earlier, looped, warnings, cleanups, ..report }
    }
}

impl Flight {
    /// A pipeline built from `parts` with `hooks`' `beforeRequest` hooks as its hooks stage;
    /// every hook runs through `bridge`.
    pub fn new(
        parts: PipelineParts,
        (hooks, bridge): (RequestHooks, HookBridge),
        (matchers, runtime): (Arc<MatcherRegistry>, Arc<dyn ProtocolRuntime>),
    ) -> Self {
        let (parts, refused) = if hooks.before_request.is_empty() {
            (parts, None)
        } else {
            let (refusals, refused) = watch::channel(None);
            let stage = HookStage::new(bridge.clone(), hooks.before_request, refusals);
            (PipelineParts { hooks: Arc::new(stage), ..parts }, Some(refused))
        };
        let mode = runtime.stream().map(super::stream::StreamRuntime::mode);
        let opens = parts.streams.clone().zip(mode);
        let streams = opens.map(|opens| crate::stream_pipeline(parts.clone(), opens));
        let pipeline = crate::pipeline(parts);
        let after = hooks.after_response;
        let (named, nested, reader) = (None, None, None);
        Self { pipeline, streams, bridge, after, refused, matchers, runtime, named, nested, reader }
    }

    /// The same flight whose request timeouts name `api` and the `tries` an attempt may be one of.
    #[must_use]
    pub fn naming(self, api: String, tries: u32) -> Self {
        Self { named: Some(Named { api, tries }), ..self }
    }

    /// The same flight sending its model scores' calls through `nested` (D1233).
    #[must_use]
    pub fn nesting(self, nested: Nested) -> Self {
        Self { nested: Some(nested), ..self }
    }

    /// The same flight reading its 2xx answers with `reader` (D1432).
    #[must_use]
    pub fn reading(self, reader: FormatReader) -> Self {
        Self { reader: Some(reader), ..self }
    }

    /// The format plugin reading its answers, if one does.
    pub const fn reader(&self) -> Option<&FormatReader> {
        self.reader.as_ref()
    }

    /// What its model scores' and simulated user's calls are sent with; `None` when the
    /// flight has none.
    pub const fn nested(&self) -> Option<&Nested> {
        self.nested.as_ref()
    }

    /// The runtime of the api type called.
    pub fn runtime(&self) -> &dyn ProtocolRuntime {
        &*self.runtime
    }

    /// The matchers that judge the call.
    pub fn matchers(&self) -> &MatcherRegistry {
        &self.matchers
    }

    /// Opens a stream for `call` through the stream pipeline (D420); its `afterResponse` hooks
    /// run once the exchange is done (D423).
    ///
    /// # Errors
    ///
    /// When the open failed, or when the engine has no stream transport.
    pub async fn open(&self, call: Call) -> Result<Opening, Failure> {
        let protocol = self.runtime.protocol();
        let none = || Failure::new(format!("`{}` calls need a stream transport, and none is set", protocol.key()));
        let delivery = match self.streams.clone().ok_or_else(none)?.oneshot(call).await {
            Ok(delivery) => delivery,
            Err(never) => match never {},
        };
        delivery.result.map_err(|error| self.failed(&error, delivery.attempts))
    }

    /// Sends `call`, then runs the `afterResponse` hooks on its answer; what they return is
    /// not used.
    ///
    /// # Errors
    ///
    /// A transport error under its code, a `beforeRequest` hook's failure (V5115, V5116), or an
    /// `afterResponse` hook's.
    pub async fn send(&self, call: Call) -> Result<Answer, Failure> {
        let delivery = match self.pipeline.clone().oneshot(call).await {
            Ok(delivery) => delivery,
            Err(never) => match never {},
        };
        let exchange = delivery.result.map_err(|error| self.failed(&error, delivery.attempts))?;
        let answer = self.read(exchange).await;
        self.after(&answer.exchange, || answer.response(&*self.runtime)).await?;
        Ok(answer)
    }

    /// `exchange` as answered: read by the format plugin when one reads the api's answers and
    /// it is a 2xx; any other status is left to the status check, unread.
    async fn read(&self, exchange: Exchange) -> Answer {
        let mut answer = Answer::from(exchange);
        let Some(reader) = &self.reader else { return answer };
        if !(200..300).contains(&self.runtime.status(&answer.exchange)) {
            return answer;
        }
        let root = self.runtime.response(&answer.exchange);
        answer.read = Some(Box::new(reader.read(&root).await));
        answer
    }

    /// Runs the `afterResponse` hooks on `exchange`, whose `response` root `response` gives.
    ///
    /// # Errors
    ///
    /// The first hook that failed.
    pub async fn after(&self, exchange: &Exchange, response: impl FnOnce() -> Value + Send) -> Result<(), Failure> {
        if self.after.is_empty() {
            return Ok(());
        }
        let input = json!({ "request": request::sent(&exchange.request), "response": response() });
        for hook in &self.after {
            self.bridge.call(hook, input.clone()).await.map_err(|error| hooks::failure(hook, &error))?;
        }
        Ok(())
    }

    /// Sends `call` until `poll.until` holds, waiting `poll.every` between sends; the first
    /// answer that holds is the call's.
    ///
    /// # Errors
    ///
    /// As [`Self::send`], or V5104 with the last exchange when `poll.until` does not hold
    /// within `poll.timeout`, so the events show what the server last answered.
    pub async fn poll(&self, render: &mut Render<'_>, (call, poll): (Call, &Poll)) -> Result<Answer, Halted> {
        let deadline = Instant::now() + poll.timeout.get();
        loop {
            let answer = self.send(call.clone()).await?;
            let response = self.answered(render, &answer);
            let until = (poll.until.checks.as_slice(), subject(&response, &answer.exchange));
            let results = self.judge(render, until).await.checks;
            let Some(failure) = check::verdict(&results) else { return Ok(answer) };
            if Instant::now() + poll.every.get() > deadline {
                let message = format!("poll timeout {}: `poll.until` did not hold: {}", poll.timeout, failure.message);
                let failure = Failure::new(message).with_code(Code::V5104.to_string());
                return Err(Halted::with(failure, answer.exchange));
            }
            time::sleep(poll.every.get()).await;
        }
    }

    /// Binds `answer`'s `request` and `response` roots, its `exchange` items included.
    pub fn answered(&self, render: &mut Render<'_>, answer: &Answer) -> Arc<Value> {
        bound(render, &answer.exchange, answer.response(&*self.runtime))
    }

    /// Evaluates `checks` against `subject`, running the custom ones with `{response, vars}`,
    /// then asking the model scores' apis (D1233), masked by the run's redactor so neither the
    /// results nor a failure built from them shows a masked header.
    /// The render is read before the hooks and the model calls run, so the future does not hold it.
    pub fn judge<'f>(
        &'f self,
        render: &Render<'f>,
        (checks, subject): (&'f [Check], Subject<'_>),
    ) -> impl Future<Output = Checked> + Send + use<'f> {
        let mut results = check::evaluate(&Judge::new(&self.matchers, render), checks, subject);
        let custom = checks.iter().any(|check| check.kind == CheckKind::Custom);
        let input = custom.then(|| json!({ "response": subject.response, "vars": render.hook_vars() }));
        let models = self.nested.as_ref().and_then(|nested| Pending::new(render, checks, (subject.response, nested)));
        let (bridge, redactor) = (&self.bridge, render.redactor());
        async move {
            if let Some(input) = input {
                hooks::judge(bridge, checks, (results.as_mut_slice(), &input)).await;
            }
            let warnings = match models {
                Some(pending) => pending.drive(&mut results).await,
                None => Vec::new(),
            };
            Checked { checks: results.into_iter().map(|result| redactor.check(result)).collect(), warnings }
        }
    }

    /// A transport error as a failure; a refused attempt is the failure of the hook that
    /// refused it.
    fn failed(&self, error: &TransportError, attempt: u32) -> Failure {
        let refusal = || self.refused.as_ref().and_then(|refused| refused.borrow().clone());
        let refused = if matches!(error, TransportError::InvalidRequest { .. }) { refusal() } else { None };
        refused.unwrap_or_else(|| Failure::new(self.said(error, attempt)).with_code(error.code().to_string()))
    }

    /// The error's message; a timeout names the limit, the api and the attempt (D848).
    fn said(&self, error: &TransportError, attempt: u32) -> String {
        match (error, &self.named) {
            (TransportError::Timeout { after }, Some(Named { api, tries })) => {
                format!("request timeout {} (api `{api}`, attempt {attempt}/{tries})", vc_model::Duration::new(*after))
            }
            _ => error.to_string(),
        }
    }
}
