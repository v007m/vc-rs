//! `vc mock`'s response choice (D996): the snapshot's example, else the saved recording, else
//! a body generated from the snapshot's schema or the api's own `expect`, its `save`s and the
//! request's JSON.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value};
use vc_model::{Api, CheckKind, Matcher, Method, Namespace, Program, Segment, StatusPattern, TemplateValue};
use vc_template::{FakeCx, sample_of_schema};

use crate::mock_faults::Draws;
use crate::mock_spec;
use crate::mock_values::{Maker, put};
use crate::ports::random_for;

/// Where an answer comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The snapshot's example.
    Example,
    /// A recording in `mocks/<fileId>.yaml`.
    Saved,
    /// Made from the api's shapes.
    Generated,
}

impl How {
    /// The word the route list and the log show.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Example => "example",
            Self::Saved => "saved",
            Self::Generated => "generated",
        }
    }
}

/// One `responses:` entry of a recording.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    /// The api's ID within its file.
    pub api: String,
    pub method: String,
    /// The path with its query.
    pub path: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

/// An answer, before it is a response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub body: Option<Value>,
    /// The saved headers, for a saved answer.
    pub headers: Vec<(String, String)>,
    pub how: How,
}

/// One request, as the answer needs it.
pub struct Asked<'a> {
    pub api: &'a Api,
    /// The path with its query, as sent.
    pub target: &'a str,
    /// The request's body, when it is JSON.
    pub body: Option<&'a Value>,
}

/// What every answer in a session reads.
pub struct Answers {
    pub program: Arc<Program>,
    /// Each api file's snapshot, by file ID.
    pub snapshots: HashMap<String, Value>,
    /// Each api file's recordings, by file ID.
    pub saved: HashMap<String, Vec<Saved>>,
    pub seed: u64,
    /// When the session started, for generated times.
    pub started_ms: u64,
}

impl Answers {
    /// Where `api`'s answers come from, for the route list.
    pub fn how(&self, api: &Api) -> How {
        if self.example(api).is_some() {
            How::Example
        } else if self.saved_for(api, "").is_some() {
            How::Saved
        } else {
            How::Generated
        }
    }

    /// The answer to `asked`.
    pub fn answer(&self, asked: &Asked<'_>) -> Answer {
        let status = status(asked.api);
        if let Some(body) = self.example(asked.api) {
            return Answer { status, body: Some(body), headers: Vec::new(), how: How::Example };
        }
        if let Some(saved) = self.saved_for(asked.api, asked.target) {
            let headers = saved.headers.clone();
            return Answer { status: saved.status, body: Some(saved.body.clone()), headers, how: How::Saved };
        }
        Answer { status, body: self.generated(asked), headers: Vec::new(), how: How::Generated }
    }

    /// `api`'s full ID and its file's ID.
    pub fn names(&self, api: &Api) -> (&str, &str) {
        let program = &self.program;
        (program.str(api.id.sym()).unwrap_or_default(), program.str(api.group.sym()).unwrap_or_default())
    }

    fn operation(&self, api: &Api) -> Option<mock_spec::Operation<'_>> {
        let doc = self.snapshots.get(self.names(api).1)?;
        mock_spec::operation(doc, api.operation_id.as_deref()?)
    }

    fn example(&self, api: &Api) -> Option<Value> {
        self.operation(api)?.example()
    }

    /// The entry for `api` and `target`, else `api`'s first.
    fn saved_for(&self, api: &Api, target: &str) -> Option<&Saved> {
        let (id, file) = self.names(api);
        let local = id.rsplit('#').next().unwrap_or(id);
        let method = api.method.name();
        let entries = self.saved.get(file)?.iter().filter(|saved| saved.api == local || saved.api == id);
        let mut entries = entries.peekable();
        let first = entries.peek().copied();
        entries.find(|saved| saved.method.eq_ignore_ascii_case(method) && saved.path == target).or(first)
    }

    /// A body made from the snapshot's schema, else the api's `expect`; its saves filled and the
    /// request laid over it.
    fn generated(&self, asked: &Asked<'_>) -> Option<Value> {
        let (id, file) = self.names(asked.api);
        let draws = Draws(random_for(self.seed, &format!("{id} {}", asked.target)));
        let cx = FakeCx::new(&draws, self.started_ms);
        let maker = Maker { program: &self.program, cx: &cx };
        let schema = self.operation(asked.api).and_then(|operation| operation.response_schema());
        let doc = self.snapshots.get(file);
        let made = match (schema, doc) {
            (Some(schema), Some(doc)) => Some(sample_of_schema(schema, doc, &cx)),
            _ => maker.body_of(&asked.api.expect),
        };
        let made = saves(&maker, asked.api, made);
        overlay(asked.api.method, made, asked.body)
    }
}

/// The api's `expect.status`, its first code or a class's first; else its type's success.
pub fn status(api: &Api) -> u16 {
    let written = api.expect.checks.iter().find_map(|check| match (&check.kind, &check.matcher) {
        (CheckKind::Status, Matcher::Status(patterns)) => patterns.first().copied(),
        _ => None,
    });
    code(written.unwrap_or_else(|| api.success_status()))
}

fn code(pattern: StatusPattern) -> u16 {
    match pattern {
        StatusPattern::Code(code) => code,
        StatusPattern::Class(class) => u16::from(class).saturating_mul(100),
        StatusPattern::Grpc(_) => 200,
    }
}

/// `made` with a value at each `${response.body.<path>}` a save reads and `made` lacks.
fn saves(maker: &Maker<'_>, api: &Api, made: Option<Value>) -> Option<Value> {
    let mut body = made;
    for (name, value) in &api.save.values {
        let TemplateValue::String(template) = value else { continue };
        let Some(reference) = template.single_ref().filter(|reference| reference.ns == Namespace::Response) else {
            continue;
        };
        let Some((Segment::Key(first), rest)) = reference.path.segments.split_first() else { continue };
        let held = body.as_ref().is_some_and(|body| reached(body, rest));
        if first != "body" || rest.is_empty() || held {
            continue;
        }
        let value = maker.named(maker.program.str(name.sym()));
        body = Some(put(body.unwrap_or_else(|| Value::Object(Map::new())), rest, value));
    }
    body
}

/// Whether `body` holds a value at `segments`.
fn reached(body: &Value, segments: &[Segment]) -> bool {
    let mut at = body;
    for segment in segments {
        let next = match segment {
            Segment::Key(key) => at.get(key.as_str()),
            Segment::Index(index) => usize::try_from(*index).ok().and_then(|index| at.get(index)),
            Segment::All => at.get(0),
        };
        let Some(next) = next else { return false };
        at = next;
    }
    true
}

/// For POST, PUT and PATCH, the request's JSON object laid over `made`.
fn overlay(method: Method, made: Option<Value>, request: Option<&Value>) -> Option<Value> {
    let writes = [Method::Post, Method::Put, Method::Patch].contains(&method);
    let Some(request) = request.filter(|request| writes && request.is_object()) else { return made };
    match made {
        Some(base @ Value::Object(_)) => vc_template::extend(base, request.clone(), &[]).ok(),
        Some(other) => Some(other),
        None => Some(request.clone()),
    }
}

#[cfg(test)]
#[path = "mock_answer_tests.rs"]
mod tests;
