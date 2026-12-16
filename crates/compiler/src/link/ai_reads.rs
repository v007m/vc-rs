//! What an api's answer can be read for (D1175). `expect.ai` and `expect.rate` on an `http` or
//! `sse` api without an `ai` block are V2213, as are the token timings (`timing.firstToken`,
//! `firstAnswerToken`, `perToken`) on any api that is not an `sse` api with one: on the api, and
//! on a call that reaches it (its `expect` and its `poll.until`). Another type takes neither
//! `ai` nor `rate`, which [`protocol_keys`](super::protocol_keys) reports. A `${response.ai…}`,
//! `${response.rate…}` or token-timing read in the `save`, `expect` or `poll.until` of such an
//! api or call is V2105: nothing gives it a value. A CEL check is left alone: it may ask whether
//! the part is there, with `has(…)` or `== null` (D1186).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Namespace, Protocol, Reference, Segment};
use vc_parser::{Entry, Node};

use super::build;
use super::project::{self, Project, Source};
use super::protocol_keys;
use super::saves;
use super::uses::piece_refs;
use crate::parts::Piece;

/// The parts of a response only an `ai` api has.
const ANSWER_PARTS: [&str; 2] = ["ai", "rate"];

/// The timings only an `ai` api streamed over `sse` has.
const TOKEN_TIMINGS: [&str; 3] = ["firstToken", "firstAnswerToken", "perToken"];

/// What the api a node checks or saves from answers with: its type, and whether it has an `ai`
/// block of its own or its file's.
#[derive(Clone, Copy)]
pub struct Answers {
    protocol: Protocol,
    pub ai: bool,
}

impl Answers {
    pub fn of(project: &Project<'_>, source: &Source<'_>, api: &Node) -> Self {
        let blocks = build::ai_blocks(project, source, api);
        let ai = blocks.is_some_and(|blocks| blocks.iter().any(Option::is_some));
        Self { protocol: project.protocol(source.root, api), ai }
    }

    /// Whether the api has token timings: an `ai` api that streams.
    pub fn timed(self) -> bool {
        self.ai && self.protocol == Protocol::Sse
    }
}

pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        let apis = project::list(source.root, "apis").iter().filter(|_| source.kind == FileKind::Api);
        for api in apis {
            diagnostics.extend(reads(source, api, Answers::of(project, source, api)));
        }
        for (call, _) in protocol_keys::calls(project, source) {
            let Some(item) = saves::called(project, (source, call)) else { continue };
            let answers = Answers::of(project, project.source(item), item.node);
            diagnostics.extend(reads(source, call, answers));
        }
    }
    diagnostics
}

/// The problems of what `node`, an api or a call, checks and saves of `answers`.
fn reads(source: &Source<'_>, node: &Node, answers: Answers) -> Vec<Diagnostic> {
    let until = node.get("poll").and_then(|poll| poll.get("until"));
    let checks: Vec<&Node> = node.get("expect").into_iter().chain(until).collect();
    let mut found: Vec<Diagnostic> = checks.iter().flat_map(|checks| keys(checks, answers)).collect();
    for read in checks.into_iter().chain(node.get("save")) {
        let mut references = Vec::new();
        let templates = source.pieces(read.span, &[]).filter(|piece| !matches!(piece, Piece::Cel(_)));
        templates.for_each(|piece| piece_refs(piece, &mut references));
        found.extend(references.into_iter().filter_map(|reference| unread(reference, answers)));
    }
    found
}

/// V2213 for each key of `checks` the api's answers lack.
fn keys(checks: &Node, answers: Answers) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if build::takes_ai(answers.protocol) && !answers.ai {
        let parts = checks.entries().iter().filter(|entry| ANSWER_PARTS.contains(&entry.key.as_str()));
        found.extend(parts.map(no_answer));
    }
    if !answers.timed() {
        let timings = checks.get("timing").map(Node::entries).unwrap_or_default();
        let tokens = timings.iter().filter(|entry| TOKEN_TIMINGS.contains(&entry.key.as_str()));
        found.extend(tokens.map(|entry| untimed(entry, answers)));
    }
    found
}

fn no_answer(entry: &Entry) -> Diagnostic {
    let key = entry.key.as_str();
    Diagnostic::new(Code::V2213, entry.key_span, format!("`{key}` does not apply to an api without an `ai` block"))
        .label("the api reads no model's answer")
        .help(format!(
            "add an `ai` block, such as `ai: {{format: openai-chat}}`, to the api or its file, or remove `{key}`"
        ))
}

fn untimed(entry: &Entry, answers: Answers) -> Diagnostic {
    let key = entry.key.as_str();
    let (message, label) = if answers.ai {
        (format!("`{key}` does not apply to {} api", answers.protocol.named()), "a whole body has no token times")
    } else {
        (format!("`{key}` does not apply to an api without an `ai` block"), "the api reads no model's answer")
    };
    Diagnostic::new(Code::V2213, entry.key_span, message).label(label).help(format!(
        "token timings are told from a streamed answer: make the api `type: sse` with an `ai` block, or remove `{key}` and check `total`"
    ))
}

/// V2105 when `reference` reads a part of `response` the api's answers lack.
fn unread(reference: &Reference, answers: Answers) -> Option<Diagnostic> {
    if reference.ns != Namespace::Response {
        return None;
    }
    let key = |at: usize| match reference.path.segments.get(at) {
        Some(Segment::Key(key)) => key.as_str(),
        _ => "",
    };
    let (read, why) = match (key(0), key(1)) {
        (part, _) if ANSWER_PARTS.contains(&part) && !answers.ai => (part.to_owned(), "the api has no `ai` block"),
        ("timing", timing) if TOKEN_TIMINGS.contains(&timing) && !answers.timed() => {
            (format!("timing.{timing}"), "the api is not an `sse` api with an `ai` block")
        }
        _ => return None,
    };
    let message = format!("`response.{read}` has no value here: {why}");
    Some(Diagnostic::new(Code::V2105, reference.span, message).label("never set").help(
        "add an `ai` block to the api (an `sse` one for token timings), or read `response.body` or `response.timing.total`",
    ))
}

#[cfg(test)]
#[path = "ai_reads_tests.rs"]
mod tests;
