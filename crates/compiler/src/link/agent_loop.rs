//! Where `loop` fits (D1350): on a `call` whose api converses. The api needs an `ai` block whose
//! format converses (`openai-chat`, `openai-responses`, `anthropic`, `gemini`) and a JSON body,
//! and no model score may name it; each gap is V2224, as is `loop` beside `cache`. `loop` beside
//! `poll` is V2214, `scores` in `loop.until` V2213, and `tools` without `loop` V2211, whose fix
//! adds `loop: {max: 10}`. On a call without `loop`, `expect.ai` paths and `${response.ai…}`
//! reads under `loop` or `turns` are V2213: only a conversation has them (D1355).

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix};
use vc_model::{AiFormatName, AiSpec, FILE_KEY, Namespace, PluginFormatRef, Reference, Segment};
use vc_parser::{Entry, Node, Value};

use super::build;
use super::model_scores::{self, Asker};
use super::project::{self, Item, Project, Source};
use super::protocol_keys::{self, remove_fix};
use super::saves;
use super::tools::unfit;
use super::uses::piece_refs;
use crate::parts::Piece;

/// The parts of `response.ai` only a looped call has.
const LOOP_PARTS: [&str; 2] = ["loop", "turns"];

/// The single-key body maps that are not JSON.
const NOT_JSON: [&str; 2] = [FILE_KEY, "$base64"];

pub fn check(project: &Project<'_>) -> Diagnostics {
    let models = model_scores::model_apis(project);
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for (call, _) in protocol_keys::calls(project, source) {
            diagnostics.extend(holder(project, (source, call), &models));
        }
    }
    diagnostics
}

/// The problems of `loop` and `tools` on one call.
fn holder(
    project: &Project<'_>,
    (source, node): (&Source<'_>, &Node),
    models: &BTreeMap<String, Asker>,
) -> Vec<Diagnostic> {
    let Some(looped) = node.entry("loop") else {
        let mut found: Vec<Diagnostic> =
            node.entry("tools").map(|tools| unlooped(source, node, tools)).into_iter().collect();
        found.extend(loop_reads(source, node));
        return found;
    };
    let mut found = clashes(source, node);
    found.extend(until_scores(&looped.value));
    if let Some(item) = saves::called(project, (source, node)) {
        found.extend(unfit_api(project, (looped, node, item), models));
    }
    found
}

/// V2211 at `tools` on a call without `loop`, with the fix that adds it.
fn unlooped(source: &Source<'_>, node: &Node, tools: &Entry) -> Diagnostic {
    let diagnostic = Diagnostic::new(Code::V2211, tools.key_span, "`tools` on a call without `loop`")
        .label("needs `loop`")
        .help("`tools` answers the model's tool calls in a conversation: add `loop: {max: 10}`, or remove `tools`");
    match project::first_key(source, node, "loop: {max: 10}") {
        Some(edit) => diagnostic.fix(Fix::certain("Add `loop: {max: 10}`", vec![edit])),
        None => diagnostic,
    }
}

/// V2214 for `poll` and V2224 for `cache` beside `loop`, each with a fix that drops it.
fn clashes(source: &Source<'_>, node: &Node) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if let Some(poll) = node.entry("poll") {
        let diagnostic = Diagnostic::new(Code::V2214, poll.key_span, "`loop` and `poll` exclude each other")
            .label("only one of them can apply")
            .help("`loop.until` ends a conversation early; `poll` re-sends one request");
        found.push(remove_fix(diagnostic, source, poll));
    }
    if let Some(cache) = node.entry("cache") {
        let message = "`cache` on a looped call".to_owned();
        let diagnostic = unfit(cache.key_span, message, "a conversation is judged each run; its saves are not reused");
        found.push(remove_fix(diagnostic, source, cache));
    }
    found
}

/// V2213 for `scores` in `loop.until`: a turn is judged by its checks, a conversation by its scores.
fn until_scores(looped: &Node) -> Option<Diagnostic> {
    let scores = looped.get("until")?.entry("scores")?;
    let diagnostic = Diagnostic::new(Code::V2213, scores.key_span, "`scores` does not apply to `loop.until`");
    Some(diagnostic.label("judged once, on the whole conversation").help("move the scores to the call's `expect`"))
}

/// V2224 when the api `item` cannot converse, or a model score names it.
fn unfit_api(
    project: &Project<'_>,
    (looped, call, item): (&Entry, &Node, Item<'_>),
    models: &BTreeMap<String, Asker>,
) -> Option<Diagnostic> {
    let source = project.source(item);
    let full = source.full(project::text(item.node, "id")?);
    let spec = build::ai_spec(project, source, item.node);
    let why = match spec.as_ref() {
        _ if let Some(asker) = models.get(&full) => format!("{} calls it, and its call is not an action", asker.who()),
        None => "it has no `ai` block, so its answers cannot be read".to_owned(),
        Some(spec) if !spec.format.converses() => silent(spec),
        Some(_) if !json_body(call.get("body").or_else(|| item.node.get("body"))) => "its body is not JSON".to_owned(),
        Some(_) => return None,
    };
    let help = match spec.map(|spec| spec.format) {
        Some(AiFormatName::Custom | AiFormatName::OpenaiEmbeddings | AiFormatName::Plugin) | None => {
            "give the api `ai: {format: openai-chat}` (or `openai-responses`, `anthropic`, `gemini`)"
        }
        Some(_) => "a loop appends to a JSON body: write the request as a map",
    };
    Some(unfit(looped.key_span, format!("`{full}` cannot hold a conversation: {why}"), help))
}

/// Why an api read with `spec`'s format cannot converse: a built-in's name, or the plugin
/// format's (D1431).
fn silent(spec: &AiSpec) -> String {
    let built_in = || format!("its format `{}` does not converse", spec.format.key());
    let added = |added: &PluginFormatRef| {
        format!("its format `{}` does not converse: a plugin format reads answers only", added.name)
    };
    spec.plugin.as_ref().map_or_else(built_in, added)
}

/// Whether a body as written is JSON: a map or a list, not text, `$file` or `$base64`.
fn json_body(body: Option<&Node>) -> bool {
    let Some(body) = body else { return true };
    match &body.value {
        Value::Scalar(_) => false,
        Value::Seq(_) => true,
        Value::Map(entries) => !matches!(entries.as_slice(), [only] if NOT_JSON.contains(&only.key.as_str())),
    }
}

/// V2213 for each `expect.ai` path and `${response.ai…}` read under `loop` or `turns` on a call
/// without `loop`.
fn loop_reads(source: &Source<'_>, node: &Node) -> Vec<Diagnostic> {
    let until = node.get("poll").and_then(|poll| poll.get("until"));
    let checks: Vec<&Node> = node.get("expect").into_iter().chain(until).collect();
    let paths = checks.iter().filter_map(|checks| checks.get("ai")).flat_map(Node::entries);
    let mut found: Vec<Diagnostic> = paths
        .filter(|entry| loop_part(first_word(&entry.key)))
        .map(|entry| unread(entry.key_span, &entry.key))
        .collect();
    for read in checks.into_iter().chain(node.get("save")) {
        let mut references = Vec::new();
        let templates = source.pieces(read.span, &[]).filter(|piece| !matches!(piece, Piece::Cel(_)));
        templates.for_each(|piece| piece_refs(piece, &mut references));
        found.extend(
            references
                .into_iter()
                .filter_map(read_part)
                .map(|(span, part)| unread(span, &format!("response.ai.{part}"))),
        );
    }
    found
}

fn first_word(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or_default()
}

fn loop_part(word: &str) -> bool {
    LOOP_PARTS.contains(&word)
}

/// The span and part of a `response.ai.loop…` or `response.ai.turns…` read.
fn read_part(reference: &Reference) -> Option<(vc_model::SourceSpan, &str)> {
    if reference.ns != Namespace::Response {
        return None;
    }
    match reference.path.segments.as_slice() {
        [Segment::Key(ai), Segment::Key(part), ..] if ai == "ai" && loop_part(part) => {
            Some((reference.span, part.as_str()))
        }
        _ => None,
    }
}

fn unread(span: vc_model::SourceSpan, read: &str) -> Diagnostic {
    let message = format!("`{read}` has a value only on a call with `loop`");
    Diagnostic::new(Code::V2213, span, message)
        .label("this call does not loop")
        .help("add `loop: {max: 10}` to talk with the model in turns, or read `text` and `toolCalls` of this answer")
}

#[cfg(test)]
#[path = "agent_loop_tests.rs"]
mod tests;
