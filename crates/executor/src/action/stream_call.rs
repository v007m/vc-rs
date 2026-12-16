//! A stream call (D377–D385, D421–D424): renders its `send` items, opens the stream through the
//! request pipeline, then sends and reads against the call's deadline, judging each message
//! against the `receive` the [`ExchangeCursor`] waits on.

use std::slice;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use http::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use tokio::time::{self, Instant};
use vc_diagnostics::Code;
use vc_interfaces::{MessageStream, OutgoingFrame, StreamFrame};
use vc_model::{
    Action, ActionId, Api, Exchange, ExchangeItem, ExchangeKind, Failure, Matcher, Origin, StreamMessage, TemplateValue,
};

use super::exchange::{ExchangeCursor, Fed, Item, Unmet};
use super::flight::{Answer, Flight, Halted};
use super::request;
use super::stream::{Decoder, StreamRuntime};
use crate::check::Judge;
use crate::{Call, Opening, Render};

/// The header a reconnect resumes with (D385).
const LAST_EVENT_ID: HeaderName = HeaderName::from_static("last-event-id");
/// The wait before a reconnect when the server sent no `retry`.
const RECONNECT_WAIT: Duration = Duration::from_secs(1);

/// The stream call asked for: the step and the api it calls.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    /// The step and its id.
    pub action: (ActionId, &'a Action),
    /// The api it calls.
    pub api: &'a Api,
}

impl<'a> Asked<'a> {
    /// The exchange run: the step's own (its test's included, D417), else the api's.
    fn items(self) -> &'a [ExchangeItem] {
        self.action.1.exchange.as_deref().unwrap_or(&self.api.exchange)
    }

    /// Where that exchange was written.
    const fn origin(self) -> Origin {
        if self.action.1.exchange.is_some() { Origin::Action(self.action.0) } else { Origin::Api(self.api.id) }
    }
}

/// Runs the stream call `call` asked by `asked` through `flight`.
///
/// # Errors
///
/// When the open fails, a `send` does not render, or an `afterResponse` hook fails. A failure
/// after the stream opened is a failed `messages` check instead (D425).
pub async fn run(flight: &Flight, render: &mut Render<'_>, (call, asked): (Call, Asked<'_>)) -> Result<Answer, Halted> {
    let runtime = flight.runtime().stream().ok_or_else(|| Failure::new("the api type reads no stream"))?;
    let mut session = Session::new(runtime, asked, (render, &call))?;
    let (head, ended, opening) = session.converse((flight, render), call).await?;
    close(opening, (session.deadline, &ended)).await;
    let answer = session.answer(&Judge::new(flight.matchers(), &*render), (head, ended));
    let after = flight.after(&answer.exchange, || answer.response(flight.runtime())).await;
    after.map_err(|failure| Halted::with(failure, answer.exchange.clone()))?;
    Ok(answer)
}

/// How a read of one connection ended.
#[derive(Debug)]
enum Ended {
    /// The exchange is done.
    Done,
    /// The stream did not open, or opened as something its type does not read (V5131).
    Refused(String),
    /// The server ended the stream.
    Closed,
    /// The connection broke; it ends the read as a close does (D424).
    Dropped(String),
    /// The reconnect answered with no stream this type reads (D425).
    Unresumed(String),
    /// The call's time limit passed.
    TimedOut(Duration),
    /// A `send`, the size cap or a reconnect failed after the stream opened (D425).
    Failed(Failure),
}

/// One exchange item as the driver reads it.
struct Shape<'a> {
    send: Option<&'a TemplateValue>,
    entries: &'a [Matcher],
    grouped: bool,
}

fn shape(kind: &ExchangeKind) -> Shape<'_> {
    match kind {
        ExchangeKind::Send(value) => Shape { send: Some(value), entries: &[], grouped: false },
        ExchangeKind::Receive(matcher) => Shape { send: None, entries: slice::from_ref(matcher), grouped: false },
        ExchangeKind::Group(matchers) => Shape { send: None, entries: matchers, grouped: true },
    }
}

/// A rendered `send` value and the frame it goes out as.
type Sent = (Value, OutgoingFrame);

/// One stream call's state across its connections.
struct Session<'a> {
    runtime: &'a dyn StreamRuntime,
    asked: Asked<'a>,
    shapes: Vec<Shape<'a>>,
    cursor: ExchangeCursor,
    decoder: Box<dyn Decoder>,
    sends: Vec<Option<Sent>>,
    items: Vec<Value>,
    messages: Vec<StreamMessage>,
    trailers: HeaderMap,
    finished: bool,
    kept: u64,
    limit: u64,
    timeout: Duration,
    deadline: Instant,
    /// When the first request went out: each message's `at` counts from it (D1175).
    started: Instant,
}

impl<'a> Session<'a> {
    /// A session for `asked`, its sends rendered and encoded before anything opens (D377).
    fn new(
        runtime: &'a dyn StreamRuntime,
        asked: Asked<'a>,
        (render, call): (&Render<'_>, &Call),
    ) -> Result<Self, Failure> {
        let shapes: Vec<_> = asked.items().iter().map(|item| shape(&item.kind)).collect();
        let sends = shapes.iter().map(|shape| shape.send.map(|value| sent(runtime, render, value)).transpose());
        let sends = sends.collect::<Result<Vec<_>, _>>()?;
        let plan = shapes
            .iter()
            .map(|shape| if shape.send.is_some() { Item::Send } else { Item::Receive(shape.entries.len()) });
        let cursor = ExchangeCursor::new(plan.collect());
        Ok(Self {
            runtime,
            asked,
            items: vec![Value::Null; shapes.len()],
            shapes,
            cursor,
            decoder: runtime.decoder(),
            sends,
            messages: Vec::new(),
            trailers: HeaderMap::new(),
            finished: false,
            kept: 0,
            limit: call.ctx.body_limit.bytes(),
            timeout: call.timeout,
            deadline: Instant::now() + call.timeout,
            started: Instant::now(),
        })
    }

    /// Opens the stream and reads on it, then once more on a reconnect when the stream
    /// reconnects (D385): the opening head, how the read ended, and the opening still held.
    async fn converse(
        &mut self,
        (flight, render): (&Flight, &mut Render<'_>),
        mut call: Call,
    ) -> Result<(Exchange, Ended, Option<Opening>), Failure> {
        if self.runtime.folds() {
            call.request.body = self.fold(&call.request.body);
        }
        let mut opening = flight.open(call.clone()).await?;
        self.deadline = Instant::now() + call.timeout;
        self.started = Instant::now().checked_sub(opening.head.timing.first_byte).unwrap_or_else(Instant::now);
        let head = opening.head.clone();
        let ended = self.read((flight, render), &mut opening).await.unwrap_or_else(Ended::Failed);
        if !self.resumes(&ended) {
            return Ok((head, ended, Some(opening)));
        }
        drop(opening);
        let (ended, opening) = self.reconnect((flight, render), (call, ended)).await;
        Ok((head, ended, opening))
    }

    /// Sends and reads on `opening` until the exchange is done or the stream ends.
    async fn read(
        &mut self,
        (flight, render): (&Flight, &mut Render<'_>),
        opening: &mut Opening,
    ) -> Result<Ended, Failure> {
        if let Some(reason) = refusal(self.runtime, opening) {
            return Ok(Ended::Refused(reason));
        }
        let Some(stream) = opening.stream.as_deref_mut() else { return Ok(Ended::Closed) };
        let drains = self.runtime.drains();
        loop {
            self.send_due(stream).await?;
            if self.cursor.is_done() && !self.cursor.reads_to_end() && !drains {
                return Ok(Ended::Done);
            }
            let frame = match time::timeout_at(self.deadline, stream.next()).await {
                Err(_) if drains && self.cursor.is_done() => return Ok(Ended::Done),
                Err(_) => return Ok(Ended::TimedOut(self.timeout)),
                Ok(None) => return Ok(Ended::Closed),
                Ok(Some(Err(error))) => return Ok(Ended::Dropped(error.to_string())),
                Ok(Some(Ok(frame))) => frame,
            };
            self.frame(&Judge::new(flight.matchers(), &*render), frame)?;
        }
    }

    /// The opening request's `body` with the `send` items ahead of the first `receive` after it
    /// (D829).
    fn fold(&mut self, body: &Bytes) -> Bytes {
        let mut folded = BytesMut::from(body.as_ref());
        while let Some(item) = self.cursor.next_send() {
            let Some((value, frame)) = self.sends.get_mut(item).and_then(Option::take) else { continue };
            match frame {
                OutgoingFrame::Binary(bytes) => folded.extend_from_slice(&bytes),
                OutgoingFrame::Text(text) => folded.extend_from_slice(text.as_bytes()),
            }
            self.keep(item, value);
        }
        folded.freeze()
    }

    /// Sends each `send` item the cursor reached, then, once none is ahead, ends what the client
    /// sends (a gRPC half-close, D829).
    async fn send_due(&mut self, stream: &mut dyn MessageStream) -> Result<(), Failure> {
        while let Some(item) = self.cursor.next_send() {
            let Some((value, frame)) = self.sends.get_mut(item).and_then(Option::take) else { continue };
            within((self.deadline, self.timeout), "a `send` did not go out", stream.send(frame)).await?;
            self.keep(item, value);
        }
        if !self.finished && !self.cursor.sends_ahead() {
            self.finished = true;
            within((self.deadline, self.timeout), "the stream did not half-close", stream.finish()).await?;
        }
        Ok(())
    }

    /// Fills `item` with the `value` it sent.
    fn keep(&mut self, item: usize, value: Value) {
        if let Some(slot) = self.items.get_mut(item) {
            *slot = value;
        }
    }

    /// Decodes `frame` and feeds each message it completes to the cursor.
    fn frame(&mut self, judge: &Judge<'_>, frame: StreamFrame) -> Result<(), Failure> {
        self.kept = self.kept.saturating_add(size(&frame));
        if self.kept > self.limit {
            let message = format!("the stream's messages are larger than {} bytes", self.limit);
            return Err(Failure::new(message).with_code(Code::V5105.to_string()));
        }
        if let StreamFrame::Trailers(trailers) = frame {
            self.trailers = trailers;
            return Ok(());
        }
        for message in self.decoder.push(frame) {
            self.take(judge, message);
        }
        Ok(())
    }

    /// Keeps `message`, stamped with when it arrived, and fills the item it completes.
    fn take(&mut self, judge: &Judge<'_>, mut message: StreamMessage) {
        message.at = self.started.elapsed();
        let fits = self.fits(judge, &message);
        self.messages.push(message);
        let Fed::Met { item, pairs } = self.cursor.feed(&fits) else { return };
        let mut found = pairs.iter().filter_map(|&at| self.messages.get(at)).map(object);
        let grouped = self.shapes.get(item).is_some_and(|shape| shape.grouped);
        let value = if grouped { Value::Array(found.collect()) } else { found.next().unwrap_or_default() };
        if let Some(slot) = self.items.get_mut(item) {
            *slot = value;
        }
    }

    /// The entries of the waiting group that `message` passes.
    fn fits(&self, judge: &Judge<'_>, message: &StreamMessage) -> Vec<usize> {
        let Some(shape) = self.cursor.receiving().and_then(|item| self.shapes.get(item)) else { return Vec::new() };
        let message = object(message);
        let entries = shape.entries.iter().enumerate();
        entries.filter(|(_, matcher)| judge.matches(matcher, Some(&message)) == Ok(true)).map(|(at, _)| at).collect()
    }

    /// Whether `ended` leaves the exchange undone on a stream that reconnects (D385).
    fn resumes(&self, ended: &Ended) -> bool {
        let reconnects = self.asked.api.stream.is_some_and(|stream| stream.reconnect);
        reconnects && matches!(ended, Ended::Closed | Ended::Dropped(_)) && !self.cursor.is_done()
    }

    /// Opens the stream once more after the server's `retry`, resuming from its last `id`, and
    /// reads on it: how that read ended, and the opening held. A wait past the time limit keeps
    /// `ended`; an answer with no stream this type reads, or a failed open, ends it (D425).
    async fn reconnect(
        &mut self,
        (flight, render): (&Flight, &mut Render<'_>),
        (mut call, ended): (Call, Ended),
    ) -> (Ended, Option<Opening>) {
        let resume = self.decoder.resume();
        let wait = resume.retry.unwrap_or(RECONNECT_WAIT);
        if Instant::now() + wait > self.deadline {
            return (ended, None);
        }
        time::sleep(wait).await;
        if let Some(id) = resume.last_id.and_then(|id| HeaderValue::from_str(&id).ok()) {
            drop(call.request.headers.insert(LAST_EVENT_ID, id));
        }
        let mut opening = match time::timeout_at(self.deadline, flight.open(call)).await {
            Err(_) => return (Ended::TimedOut(self.timeout), None),
            Ok(Err(failure)) => return (Ended::Failed(failure), None),
            Ok(Ok(opening)) => opening,
        };
        self.decoder = self.runtime.decoder();
        match self.read((flight, render), &mut opening).await {
            Ok(Ended::Refused(reason)) => (Ended::Unresumed(reason), None),
            read => (read.unwrap_or_else(Ended::Failed), Some(opening)),
        }
    }
}

/// Awaits `step` before `deadline`: V5104, naming `timeout`, when it passes, else the step's own
/// error.
async fn within(
    (deadline, timeout): (Instant, Duration),
    what: &str,
    step: impl Future<Output = Result<(), vc_interfaces::TransportError>>,
) -> Result<(), Failure> {
    let Ok(done) = time::timeout_at(deadline, step).await else {
        let message = format!("{what} within the {} time limit", vc_model::Duration::new(timeout));
        return Err(Failure::new(message).with_code(Code::V5104.to_string()));
    };
    done.map_err(|error| Failure::new(error.to_string()).with_code(error.code().to_string()))
}

/// The `send` value `value` renders to, and the frame `runtime` sends it as.
fn sent(runtime: &dyn StreamRuntime, render: &Render<'_>, value: &TemplateValue) -> Result<Sent, Failure> {
    let value = render.value(value).map_err(request::failed)?;
    let frame = runtime.encode(&value)?;
    Ok((value, frame))
}

/// Why `opening` is not a stream `runtime` reads, if it is not.
pub fn refusal(runtime: &dyn StreamRuntime, opening: &Opening) -> Option<String> {
    match opening.stream {
        None => Some(format!("the server answered {}", opening.head.response.status.as_u16())),
        Some(_) => runtime.opened(&opening.head).err(),
    }
}

/// Closes a stream whose exchange is done (a WebSocket close 1000), before `deadline`, then
/// drops the opening, so its host permit goes before the `afterResponse` hooks run.
async fn close(opening: Option<Opening>, (deadline, ended): (Instant, &Ended)) {
    let Some(mut opening) = opening else { return };
    if let (Some(stream), Ended::Done) = (opening.stream.as_deref_mut(), ended) {
        drop(time::timeout_at(deadline, stream.close(1000)).await);
    }
}

fn object(message: &StreamMessage) -> Value {
    Value::Object(message.fields.clone())
}

/// The bytes `frame` carries, as `body_limit` counts them.
fn size(frame: &StreamFrame) -> u64 {
    let len = match frame {
        StreamFrame::Chunk(bytes) | StreamFrame::Binary(bytes) => bytes.len(),
        StreamFrame::Text(text) => text.len(),
        StreamFrame::Close { reason, .. } => reason.len(),
        StreamFrame::Trailers(trailers) => trailers.iter().map(|(name, value)| name.as_str().len() + value.len()).sum(),
    };
    u64::try_from(len).unwrap_or(u64::MAX)
}

#[path = "stream_answer.rs"]
mod answer;

#[cfg(test)]
#[path = "stream_call_tests.rs"]
mod tests;
