use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tower::ServiceExt;
use vc_interfaces::SendContext;
use vc_model::{
    Action, ActionId, ActionKind, ActionOutcome, Api, Check, CheckResult, Exchange, Failure, Namespace, Origin, Program,
};

use super::call_parts::{cleanup, judged, saves};
use super::converse;
use super::flight::{Answer, Checked, Conversed, Flight, Halted};
use super::format_read;
use super::held::Held;
use super::hooks::{self, HookBridge};
use super::protocol::{ProtocolRuntime, ProtocolRuntimes};
use super::reflection;
use super::request;
use super::stream_call::{self, Asked};
use super::{ActionCx, ActionExecutor, ActionRequest, LiveStream, ReflectedAt};
use super::{auth, http_retry};
use crate::ai::Pricing;
use crate::check::{self, Judge, MatcherRegistry, Subject};
use crate::{ActionReport, Call, LoopReport, PendingCleanup, Pipeline, PipelineParts, Redactor, Render};

/// The per-attempt limit when neither the api nor the config's `defaults` sets a `timeout`.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// Runs `call:` actions through the request pipeline.
///
/// It renders the request from the action's scope and sends it; with `poll`, it sends again
/// every `every` until the `until` checks hold or `timeout` passes (V5104). It then evaluates
/// the merged checks, with the api's success status (D386) when none checks the status. On a
/// response of that success status (`2xx`; `101` on a `websocket` api), it registers the api's
/// `cleanup` with its vars rendered against the response, whatever the checks or its
/// `expect.status` say (D71, D387), unless the action is `keep` or is itself a cleanup. Only when every
/// check holds does it save the api's `save` values, when the status matches the api's `saveOn`
/// (D191), and then the action's. A `graphql` call fails on a response with errors unless an
/// `expect.errors` check judges them (V5123, D855); such a response registers no cleanup and,
/// under the default `saveOn`, runs no api `save` (D345), and a 2xx one its runtime cannot read
/// fails (V5124). An `ai` answer with token counts but no price warns (V5144, D1176). Every
/// warning is masked by the run's redactor.
#[derive(Clone)]
pub struct CallExecutor {
    pub(super) parts: PipelineParts,
    matchers: Arc<MatcherRegistry>,
    pub(super) runtimes: Arc<ProtocolRuntimes>,
}

impl std::fmt::Debug for CallExecutor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let runtimes = &self.runtimes;
        f.debug_struct("CallExecutor")
            .field("matchers", &self.matchers)
            .field("runtimes", runtimes)
            .finish_non_exhaustive()
    }
}

impl CallExecutor {
    /// An executor that sends through a pipeline built from `parts`, with the retry of each call
    /// set by its api's or the config's `http.retry` (D143), and judges with the
    /// standard matchers.
    #[must_use]
    pub fn new(parts: PipelineParts) -> Self {
        let runtimes = Arc::new(ProtocolRuntimes::standard());
        Self { parts, matchers: Arc::new(MatcherRegistry::standard()), runtimes }
    }

    /// The executor with `runtimes` in place of the standard ones.
    #[cfg(test)]
    #[must_use]
    pub fn with_runtimes(self, runtimes: ProtocolRuntimes) -> Self {
        Self { runtimes: Arc::new(runtimes), ..self }
    }

    /// What sending `request` needs: its action and api, the render of its scope, the call
    /// rendered for the api's runtime, and its flight, with the api's auth and hooks, which
    /// sends any model score's calls through [`Nested`] (D1233). Its render reads `rewritten`'s
    /// answers to its asking pipes, and the fake values drawn while they were collected (D1448).
    pub(super) fn begin<'r>(&self, request: &'r ActionRequest, mut rewritten: Rewritten) -> Result<Begun<'r>, Failure> {
        let action =
            request.cx.action(request.action).ok_or_else(|| Failure::new("the action is not in the program"))?;
        let api = called(&request.cx.program, action)
            .ok_or_else(|| Failure::new("the action calls no api in the program"))?;
        let mut render = Render::new(request).map_err(request::failed)?;
        let pinned = rewritten.url.take();
        rewritten.apply(&mut render);
        let Ready { call, trip, runtime, pricing } =
            self.ready(&request.cx, &mut render, (request.action, action, api, pinned.as_ref().map(ReflectedAt::url)))?;
        let trip = trip.nesting(Nested::new(Arc::clone(&request.cx), self.clone(), request.action));
        Ok(Begun { action, api, render, runtime, call, trip, pricing })
    }

    /// The call action `id` makes to `api`, rendered by `render`, and the flight it goes
    /// through, with the api's runtime and pricing; bound and sent to `pinned` when the call
    /// rendered its URL to ask the server's reflection (D1770).
    pub(super) fn ready(
        &self,
        cx: &Arc<ActionCx>,
        render: &mut Render<'_>,
        (id, action, api, pinned): (ActionId, &Action, &Api, Option<&http::Uri>),
    ) -> Result<Ready, Failure> {
        let program = &cx.program;
        let pricing = self.runtimes.pricing(render, (api, program))?;
        let url = reflection::url(render, (api, action), pinned)?;
        let runtime = self.runtimes.bound((cx.descriptors(), url.as_ref()), (api, pricing.clone()))?;
        let client_cert = auth::cert_choice(program, cx.client_certs(), (api, action))?;
        let call = Call {
            request: reflection::sent_to(runtime.request(render, api, (id, action))?, url.as_ref())?,
            timeout: timeout(program, api, action),
            ctx: SendContext { client_cert, ..SendContext::default() },
        };
        let format_reader = format_read::reader(&self.parts, (cx, api, runtime.stream().is_some()), pricing.clone())?;
        let trip = self.flight(cx, render, (api, action, Arc::clone(&runtime)))?;
        let trip = match format_reader {
            Some(found) => trip.reading(found),
            None => trip,
        };
        Ok(Ready { call, trip, runtime, pricing })
    }

    async fn call(&self, request: &ActionRequest) -> Result<ActionReport, Halted> {
        let mut rewritten = self.prepared(request).await?;
        let reflected_at = rewritten.url.clone();
        let notes = std::mem::take(&mut rewritten.notes);
        let Begun { action, api, mut render, runtime, call, trip, pricing } = self.begin(request, rewritten)?;
        let asked = Asked { action: (request.action, action), api };
        let answer = self.answer((&trip, &mut render), (call, asked, request)).await?;
        let response = trip.answered(&mut render, &answer);
        let expected = converse::defaulted(judged(request, action, api), (request.action, action));
        let Checked { mut checks, warnings: scored } =
            trip.judge(&render, (&*expected, subject(&response, &answer.exchange))).await;
        let held = Held::new(answer.errors(&*runtime, &response)).judged_as(api);
        let Answer { exchange, checks: made, conversed, .. } = answer;
        checks.extend(made.into_iter().map(|check| render.redactor().check(check)));
        converse::worded(&mut checks, (action, conversed.as_ref().map(|conversed| &conversed.transcript)));
        let answered = Answered { request, action, api, status: runtime.status(&exchange) };
        let report = self.settle(&render, &answered, (checks, &held))?;
        let unpriced = pricing.and_then(|pricing| pricing.unpriced(&response));
        let (kept, conversed) = Kept::of(conversed, exchange);
        let warnings = render.warnings().into_iter().chain(unpriced).chain(scored).chain(conversed);
        let warnings = masked(&request.cx.redactor, warnings.chain(report.warnings)).await;
        let Kept { exchanges, looped, mut cleanups } = kept;
        cleanups.extend(report.cleanups);
        let fakes = render.into_memo();
        Ok(ActionReport {
            response: Some(response),
            fakes,
            exchanges,
            warnings,
            looped,
            cleanups,
            asked: notes,
            reflected_at,
            ..report
        })
    }

    /// What the call asked by `asked` answers: every turn of its `loop` (D1349), its stream, its
    /// `poll`, or its one exchange.
    async fn answer(
        &self,
        (trip, render): (&Flight, &mut Render<'_>),
        (call, asked, request): (Call, Asked<'_>, &ActionRequest),
    ) -> Result<Answer, Halted> {
        let action = asked.action.1;
        if let Some(spec) = &action.agent_loop {
            let format = self.runtimes.format(asked.api).ok_or_else(converse::unfit)?;
            return converse::run(trip, render, (call, converse::Looped { request, asked, spec, format })).await;
        }
        Ok(match (trip.runtime().stream(), &action.poll) {
            (Some(_), _) => stream_call::run(trip, render, (call, asked)).await?,
            (None, Some(poll)) => trip.poll(render, (call, poll)).await?,
            (None, None) => trip.send(call).await?,
        })
    }

    /// The report of an `answered` call judged by `checks`: its cleanup and saves, each held back
    /// by the response's errors as `held` says (D345). A response its runtime could not read is
    /// the first failed check (V5124).
    fn settle(
        &self,
        render: &Render<'_>,
        answered: &Answered<'_>,
        (checks, held): (Vec<CheckResult>, &Held),
    ) -> Result<ActionReport, Failure> {
        let Answered { request, action, api, status } = *answered;
        let succeeded = api.success_status().matches(status);
        let registers = !action.keep && !request.frame.keep && request.frame.given.is_none() && succeeded;
        let cleanups = if registers && held.clean() { cleanup(render, api)? } else { None };
        let mut checks = held.reported(checks, (Origin::Action(request.action), action.span));
        let default = held.defaulted(&checks, (Origin::Api(api.id), api.span));
        checks.extend(default.map(|check| render.redactor().check(check)));
        let failure = check::verdict(&checks);
        let on_status = failure.is_none() && self.on_status(render, api, status);
        let api_saves = on_status && held.saves(api);
        let specs: Vec<_> = api_saves.then_some(&api.save).into_iter().chain([&action.save]).collect();
        let saved = failure.map_or_else(|| saves(render, &specs), Err);
        let mut report = ActionReport { cleanups: cleanups.into_iter().collect(), checks, ..ActionReport::passed() };
        match saved {
            Ok(saved) => report.saved = saved,
            Err(failure) => report.outcome = ActionOutcome::Failed(failure),
        }
        Ok(report)
    }

    /// Whether the response's `status`, as its runtime reads it, matches the api's `saveOn` (D191).
    fn on_status(&self, render: &Render<'_>, api: &Api, status: u16) -> bool {
        let status = Value::from(status);
        let judge = Judge::new(&self.matchers, render);
        judge.matches(&api.save_on, Some(&status)) == Ok(true)
    }

    /// The call's flight: the pipeline from these parts with the api's retry (D143), auth and
    /// request hooks, judged with these matchers and read back through the api's `runtime`.
    fn flight(
        &self,
        cx: &Arc<ActionCx>,
        render: &mut Render<'_>,
        (api, action, runtime): (&Api, &Action, Arc<dyn ProtocolRuntime>),
    ) -> Result<Flight, Failure> {
        let program = render.program();
        let retry = http_retry::policy(program, api, &cx.values.inputs().random);
        let prepared = auth::prepare(cx, render, (api, action))?;
        let parts = auth::added(PipelineParts { retry, ..self.parts.clone() }, cx, prepared);
        let bridge =
            HookBridge::new(self.parts.hook_runner.clone(), program).with_secrets(cx.values.inputs().secrets.clone());
        let read = (Arc::clone(&self.matchers), runtime);
        let spec = api.http_retry.as_ref().unwrap_or(&program.config.http_retry);
        let named = program.str(api.id.sym()).unwrap_or_default().to_owned();
        Ok(Flight::new(parts, (hooks::request_hooks(program, api), bridge), read).naming(named, spec.attempts + 1))
    }
}

/// A call about to be sent: what [`CallExecutor::begin`] gives.
pub(super) struct Begun<'r> {
    pub action: &'r Action,
    pub api: &'r Api,
    pub render: Render<'r>,
    pub runtime: Arc<dyn ProtocolRuntime>,
    pub call: Call,
    pub trip: Flight,
    /// How its `ai` answer is priced; `None` for an api without `ai` (D1176).
    pub pricing: Option<Pricing>,
}

/// A call ready to send: what [`CallExecutor::ready`] gives.
pub(super) struct Ready {
    pub call: Call,
    pub trip: Flight,
    pub runtime: Arc<dyn ProtocolRuntime>,
    pub pricing: Option<Pricing>,
}

/// What a call's report keeps of its exchanges: every one, a looped call's earlier ones first,
/// with a looped call's notes and transcript.
struct Kept {
    exchanges: Vec<Exchange>,
    looped: Option<Box<LoopReport>>,
    /// The `call:` tools' cleanups, registered before the call's own.
    cleanups: Vec<PendingCleanup>,
}

impl Kept {
    /// The report's part of `conversed` and the last `exchange`, and its warnings.
    fn of(conversed: Option<Box<Conversed>>, exchange: Exchange) -> (Self, Vec<Failure>) {
        let Some(conversed) = conversed else {
            return (Self { exchanges: vec![exchange], looped: None, cleanups: Vec::new() }, Vec::new());
        };
        let Conversed { mut earlier, notes, transcript, warnings, cleanups, .. } = *conversed;
        earlier.push(exchange);
        let looped = Some(Box::new(LoopReport::new(notes, transcript)));
        (Self { exchanges: earlier, looped, cleanups }, warnings)
    }
}

/// A call that got its answer: what it ran, as run.
#[derive(Clone, Copy)]
struct Answered<'a> {
    request: &'a ActionRequest,
    action: &'a Action,
    api: &'a Api,
    /// The status the api's runtime read from the exchange (D824).
    status: u16,
}

/// `warnings` with the run's masked values hidden from their messages, by the built-in masking
/// and the rules, so the report holds none, whether the call answered or stopped part way (a
/// conversation's V5154 and V5155 come before its failure); the event bus masks them again on
/// the way out (`RedactingSink`), which is harmless.
async fn masked(redactor: &Redactor, warnings: impl Iterator<Item = Failure>) -> Vec<Failure> {
    let mut masked = Vec::new();
    for warning in warnings {
        masked.push(Failure { message: redactor.masked_text(&warning.message).await, ..warning });
    }
    masked
}

/// Evaluates `checks` against `subject`, masked by the run's redactor so neither the results
/// nor a failure built from them shows a masked header.
pub fn judge(
    matchers: &MatcherRegistry,
    render: &Render<'_>,
    (checks, subject): (&[Check], Subject<'_>),
) -> Vec<CheckResult> {
    let results = check::evaluate(&Judge::new(matchers, render), checks, subject);
    results.into_iter().map(|result| render.redactor().check(result)).collect()
}

/// Sends `call` through `pipeline`; a transport error fails it.
pub async fn send(pipeline: &Pipeline, call: Call) -> Result<Exchange, Failure> {
    let delivery = match pipeline.clone().oneshot(call).await {
        Ok(delivery) => delivery,
        Err(never) => match never {},
    };
    delivery.result.map_err(|error| Failure::new(error.to_string()).with_code(error.code().to_string()))
}

#[async_trait]
impl ActionExecutor for CallExecutor {
    async fn execute(&self, request: ActionRequest) -> ActionReport {
        let mut report = match self.call(&request).await {
            Ok(report) => report,
            Err(halted) => {
                let report = halted.report();
                let warnings = masked(&request.cx.redactor, report.warnings.into_iter()).await;
                ActionReport { warnings, ..report }
            }
        };
        if let ActionOutcome::Failed(failure) = report.outcome {
            report.outcome = ActionOutcome::Failed(failure.at(request.action));
        }
        report
    }

    async fn open_live(&self, request: ActionRequest) -> Result<LiveStream, Failure> {
        self.live(&request).await
    }

    fn follows(&self, program: &Program, action: &Action) -> Vec<ActionId> {
        let Some(api) = called(program, action) else { return Vec::new() };
        let tools = converse::tool_actions(action);
        api.cleanup.into_iter().chain(auth::steps(program, (api, action))).chain(tools).collect()
    }
}

/// The api a `call:` action calls; `None` for any other action.
pub fn called<'p>(program: &'p Program, action: &Action) -> Option<&'p Api> {
    let ActionKind::Call(api) = &action.kind else { return None };
    program.apis.get(api)
}

/// The per-attempt limit: the action's own `timeout` (D192), else the api's, else the config's
/// `defaults.timeout`.
pub(super) fn timeout(program: &Program, api: &Api, action: &Action) -> Duration {
    let limit = action.timeout.or(api.timeout).or(program.config.defaults.timeout);
    limit.map_or(DEFAULT_TIMEOUT, vc_model::Duration::get)
}

/// Binds `response` (as `runtime` reads it) and `request` for the checks, saves and cleanup vars;
/// returns the response.
pub fn bind(render: &mut Render<'_>, exchange: &Exchange, runtime: &dyn ProtocolRuntime) -> Arc<Value> {
    bound(render, exchange, runtime.response(exchange))
}

/// Binds `response` as the `response` root and `exchange`'s request as the `request` root.
pub fn bound(render: &mut Render<'_>, exchange: &Exchange, response: Value) -> Arc<Value> {
    let response = Arc::new(response);
    render.bind_shared(Namespace::Response, Arc::clone(&response));
    render.bind(Namespace::Request, request::sent(&exchange.request));
    response
}

/// What the checks read of `exchange`, with `response` as bound.
pub fn subject<'s>(response: &'s Value, exchange: &Exchange) -> Subject<'s> {
    Subject { response, size: u64::try_from(exchange.response.body.len()).unwrap_or(u64::MAX) }
}

#[path = "asked.rs"]
mod asked;

pub(super) use asked::Rewritten;

#[path = "nested.rs"]
mod nested;

pub use nested::{Nested, Prepared, Reply};

#[cfg(test)]
#[path = "call_tests.rs"]
mod tests;
