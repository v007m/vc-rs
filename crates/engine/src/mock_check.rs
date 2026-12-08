//! `vc mock`'s request checks (V5137, D997): with a spec snapshot, the JSON body against the
//! operation's request schema (an empty body only when `requestBody.required` is true) and each
//! required query and header parameter; without one, the top-level keys of a JSON body the api
//! writes as a map, and each `query` key it writes.

use http::HeaderMap;
use indexmap::IndexMap;
use serde_json::Value;
use vc_model::{Api, BodySpec, TemplateValue};
use vc_template::{SchemaValidator, compile_schema};

use crate::mock_answer::Answers;
use crate::mock_spec;
use crate::snapshot_guard::snapshot_path;

/// What a request to one api must hold.
#[derive(Debug, Default)]
pub struct Rules {
    schema: Option<SchemaValidator>,
    /// Whether an empty body is refused: the snapshot's `requestBody.required`, or, without a
    /// snapshot, whether the api writes a JSON map.
    body_required: bool,
    /// Top-level keys a JSON body must have; `None` when the body is not checked by keys.
    keys: Option<Vec<String>>,
    query: Vec<String>,
    headers: Vec<String>,
}

/// A request's body, as the checks see it.
#[derive(Clone, Copy, Debug)]
pub enum Body<'a> {
    /// Nothing was sent.
    Empty,
    /// JSON, parsed.
    Json(&'a Value),
    /// Bytes that are not JSON.
    Other,
}

/// One request, as the checks need it.
pub struct Sent<'a> {
    pub body: Body<'a>,
    /// The query parameter names.
    pub query: &'a [String],
    pub headers: &'a HeaderMap,
}

/// A path in the request and why it does not fit.
pub type Problem = (String, String);

impl Rules {
    /// The rules for `api`: its snapshot operation's when it has one, else its own.
    pub fn of(answers: &Answers, api: &Api) -> Self {
        let (_, file) = answers.names(api);
        let operation = answers.snapshots.get(file).zip(api.operation_id.as_deref());
        match operation.and_then(|(doc, id)| mock_spec::operation(doc, id).map(|found| (doc, found))) {
            Some((doc, operation)) => Self::from_spec(file, doc, &operation),
            None => Self::from_api(api),
        }
    }

    fn from_spec(file: &str, doc: &Value, operation: &mock_spec::Operation<'_>) -> Self {
        let schema = operation.request_pointer().and_then(|pointer| {
            let path = snapshot_path(file);
            let schemas = IndexMap::from([(path.clone(), doc.clone())]);
            compile_schema(&schemas, &format!("{path}#{pointer}")).ok()
        });
        let (mut query, mut headers) = (Vec::new(), Vec::new());
        for (place, name) in operation.required() {
            if place == "query" { query.push(name) } else { headers.push(name) }
        }
        Self { schema, body_required: operation.body_required(), keys: None, query, headers }
    }

    fn from_api(api: &Api) -> Self {
        let keys = match &api.body {
            BodySpec::Json(TemplateValue::Map(entries)) => Some(entries.keys().cloned().collect()),
            _ => None,
        };
        let query = api.query.keys().cloned().collect();
        Self { schema: None, body_required: keys.is_some(), keys, query, headers: Vec::new() }
    }

    /// Where `sent` does not fit; empty when it does.
    pub fn problems(&self, sent: &Sent<'_>) -> Vec<Problem> {
        let mut problems = self.body_problems(sent.body);
        let missing = |place: &str, name: &String| (format!("{place}.{name}"), "is required and missing".to_owned());
        let absent = self.query.iter().filter(|name| !sent.query.contains(name));
        problems.extend(absent.map(|name| missing("query", name)));
        let unsent = self.headers.iter().filter(|name| !sent.headers.contains_key(name.as_str()));
        problems.extend(unsent.map(|name| missing("headers", name)));
        problems
    }

    fn body_problems(&self, body: Body<'_>) -> Vec<Problem> {
        let wants = self.schema.is_some() || self.keys.is_some();
        let json = match body {
            Body::Json(json) => json,
            Body::Other if wants => return vec![problem("body", "is not JSON")],
            Body::Empty if self.body_required => return vec![problem("body", "is required and missing")],
            Body::Empty | Body::Other => return Vec::new(),
        };
        if let Some(schema) = &self.schema {
            return schema.breaks(json).iter().map(|text| broken(text)).collect();
        }
        let keys = self.keys.iter().flatten();
        let lacking = keys.filter(|key| json.get(key.as_str()).is_none());
        lacking.map(|key| problem(&format!("body.{key}"), "is required and missing")).collect()
    }
}

fn problem(path: &str, reason: &str) -> Problem {
    (path.to_owned(), reason.to_owned())
}

/// A schema break `/<pointer>: <reason>` as a problem at `body/<pointer>`.
fn broken(text: &str) -> Problem {
    let (pointer, reason) = text.split_once(": ").unwrap_or(("/", text));
    let path = if pointer == "/" { "body".to_owned() } else { format!("body{pointer}") };
    (path, reason.to_owned())
}

#[cfg(test)]
#[path = "mock_check_tests.rs"]
mod tests;
