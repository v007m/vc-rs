//! `vc mock`'s request handler: a fault, then the delay, then (in record mode) the real service;
//! else the route, the request checks (V5137), and the CRUD store or the api's answer. Each
//! request is logged once.

use std::collections::HashMap;

use async_trait::async_trait;
use bytes::Bytes;
use http::{HeaderName, HeaderValue, Request, Response, StatusCode};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use vc_interfaces::RequestHandler;
use vc_model::{Api, ApiId, Method};

use crate::mock::MockHit;
use crate::mock_answer::{Answer, Answers, Asked, status};
use crate::mock_check::{Body, Rules, Sent};
use crate::mock_faults::{Draws, Faults};
use crate::mock_record::{NOT_RELAYED, Place, Recorder, relayed};
use crate::mock_reply;
use crate::mock_routes::Routes;
use crate::mock_store::{Call, Done, Op, Plan, Store};

/// Everything a session's requests read.
pub struct Handler {
    pub answers: Answers,
    pub routes: Routes,
    /// Each api's request checks; empty with `--no-validate`.
    pub rules: HashMap<ApiId, Rules>,
    pub faults: Faults,
    /// The draws for delays and faults.
    pub draws: Draws,
    /// The CRUD store and its resources; `None` with `--stateless`.
    pub store: Option<(Store, Plan)>,
    /// The recorder, in record mode.
    pub recorder: Option<Recorder>,
    pub log: UnboundedSender<MockHit>,
}

/// A reply, with the api that made it and the log's note.
struct Outcome {
    response: Response<Bytes>,
    api: Option<ApiId>,
    note: Option<String>,
}

impl Outcome {
    const fn bare(response: Response<Bytes>, note: Option<String>) -> Self {
        Self { response, api: None, note }
    }
}

/// One request, routed.
struct Routed<'a> {
    api: &'a Api,
    request: &'a Request<Bytes>,
    /// The path's reference segments, in order.
    taken: Vec<String>,
}

#[async_trait]
impl RequestHandler for Handler {
    async fn handle(&self, request: Request<Bytes>) -> Response<Bytes> {
        let outcome = self.reply(&request).await;
        let api = outcome.api.and_then(|id| self.answers.program.str(id.sym())).map(str::to_owned);
        let path = request.uri().path_and_query().map_or_else(|| request.uri().path().to_owned(), ToString::to_string);
        let hit = MockHit {
            method: request.method().to_string(),
            path,
            status: outcome.response.status().as_u16(),
            api,
            note: outcome.note,
        };
        // Nobody reading the log is no reason to fail the request.
        let _ = self.log.send(hit);
        outcome.response
    }
}

impl Handler {
    async fn reply(&self, request: &Request<Bytes>) -> Outcome {
        if let Some(fault) = self.faults.fault(&self.draws) {
            return Outcome::bare(fault, Some("fault".to_owned()));
        }
        if let Some(delay) = self.faults.delay(&self.draws) {
            tokio::time::sleep(delay).await;
        }
        if let Some(recorder) = &self.recorder {
            return self.record(recorder, request).await;
        }
        let path = request.uri().path();
        let found = Method::named(request.method().as_str()).and_then(|method| self.routes.find(method, path));
        let routed = found.and_then(|(route, taken)| {
            let api = self.answers.program.apis.get(&route.api)?;
            Some(Routed { api, request, taken })
        });
        let Some(routed) = routed else {
            return Outcome::bare(mock_reply::no_route(request.method().as_str(), path), None);
        };
        let mut outcome = self.answer(&routed).await;
        outcome.api = Some(routed.api.id);
        outcome
    }

    async fn answer(&self, routed: &Routed<'_>) -> Outcome {
        let parsed = parse(routed.request.body());
        let body = parsed.as_ref().map_or_else(|kind| *kind, Body::Json);
        if let Some(rules) = self.rules.get(&routed.api.id) {
            let query = query_names(routed.request.uri().query());
            let problems = rules.problems(&Sent { body, query: &query, headers: routed.request.headers() });
            if !problems.is_empty() {
                return Outcome::bare(mock_reply::refused(&problems), Some("V5137".to_owned()));
            }
        }
        let sent = parsed.ok();
        let held = self.store.as_ref().and_then(|(store, plan)| Some((store, *plan.ops.get(&routed.api.id)?)));
        if let Some((store, (resource, op))) = held {
            return self.crud(routed, (store, resource, op), sent).await;
        }
        let target = routed.request.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str);
        let answer = self.answers.answer(&Asked { api: routed.api, target, body: sent.as_ref() });
        Outcome::bare(respond(&answer), Some(answer.how.word().to_owned()))
    }

    async fn crud(
        &self,
        routed: &Routed<'_>,
        (store, resource, op): (&Store, usize, Op),
        sent: Option<Value>,
    ) -> Outcome {
        let key = routed.taken.last().cloned();
        let made = (op == Op::Create).then(|| {
            let target = routed.request.uri().path_and_query().map_or("/", http::uri::PathAndQuery::as_str);
            self.answers.answer(&Asked { api: routed.api, target, body: sent.as_ref() })
        });
        let code = made.as_ref().map_or_else(|| status(routed.api), |answer| answer.status);
        let call = Call { resource, op, key: key.clone(), sent, made: made.and_then(|answer| answer.body) };
        let response = match store.ask(call).await {
            Done::Item(item) => mock_reply::json(code, &item),
            Done::Items(items) => mock_reply::json(code, &Value::Array(items)),
            Done::Gone => empty(code),
            Done::Missing => mock_reply::no_item(key.as_deref().unwrap_or_default()),
            Done::Taken(id) => mock_reply::taken(&id),
        };
        Outcome::bare(response, Some("crud".to_owned()))
    }

    async fn record(&self, recorder: &Recorder, request: &Request<Bytes>) -> Outcome {
        let response = match recorder.forward(request).await {
            Ok(response) => response,
            Err(reply) => return Outcome::bare(*reply, Some("V5138".to_owned())),
        };
        let path = request.uri().path();
        let found = Method::named(request.method().as_str()).and_then(|method| self.routes.find(method, path));
        let Some(api) = found.and_then(|(route, _)| self.answers.program.apis.get(&route.api)) else {
            return Outcome::bare(relayed(response), Some("recorded; not saved: no api matches".to_owned()));
        };
        let (id, file) = self.answers.names(api);
        let place = Place {
            file: file.to_owned(),
            api: id.rsplit('#').next().unwrap_or(id).to_owned(),
            method: request.method().to_string(),
            path: request.uri().path_and_query().map_or_else(|| path.to_owned(), ToString::to_string),
        };
        let note = match recorder.keep(place, &response).await {
            Ok(()) => "recorded".to_owned(),
            Err(reason) => format!("recorded; {reason}"),
        };
        Outcome { response: relayed(response), api: Some(api.id), note: Some(note) }
    }
}

/// The body as JSON, or why it is not.
fn parse(body: &[u8]) -> Result<Value, Body<'static>> {
    if body.is_empty() {
        return Err(Body::Empty);
    }
    serde_json::from_slice(body).map_err(|_| Body::Other)
}

/// The query's parameter names.
fn query_names(query: Option<&str>) -> Vec<String> {
    let pairs = query.into_iter().flat_map(|query| query.split('&')).filter(|pair| !pair.is_empty());
    pairs.map(|pair| pair.split_once('=').map_or(pair, |(name, _)| name).to_owned()).collect()
}

/// `answer` as a response: no body for none, 204 or 304; text for a saved text body; else JSON.
/// Saved headers that describe the original transfer (`NOT_RELAYED`) are left out.
pub fn respond(answer: &Answer) -> Response<Bytes> {
    let body = answer.body.as_ref().filter(|body| !body.is_null() && ![204, 304].contains(&answer.status));
    let saved_type = answer.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    let text = saved_type.is_some_and(|(_, value)| !value.contains("json"));
    let mut response = match body {
        None => empty(answer.status),
        Some(Value::String(written)) if text => {
            let mut response = empty(answer.status);
            *response.body_mut() = Bytes::from(written.clone());
            response
        }
        Some(value) => mock_reply::json(answer.status, value),
    };
    for (name, value) in &answer.headers {
        let header = HeaderName::from_bytes(name.as_bytes()).ok().zip(HeaderValue::from_str(value).ok());
        if let Some((name, value)) = header.filter(|(name, _)| !NOT_RELAYED.contains(&name.as_str())) {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

fn empty(status: u16) -> Response<Bytes> {
    let mut response = Response::new(Bytes::new());
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    response
}

#[cfg(test)]
#[path = "mock_handler_tests.rs"]
mod tests;
