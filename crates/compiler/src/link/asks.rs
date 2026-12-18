//! Asking pipes (D1448, D1460, D1461, D1467): `paraphrase` rewrites what a call sends, so it is
//! written only where a call's request is rendered. Under a key where none is (`expect`, `save`,
//! `examples`, `forEach`, `tools`, `until`, `cleanup`, `poll`, `command`, `script`) or in the
//! request of an api a model score, a simulated user or a paraphrase names, it is V2225. Its api
//! is a literal reference (V2003 when unknown); the apis it names are model apis, so
//! [`model_scores`](super::model_scores) checks them (V2219) and `prompt` is bound in them
//! (V2221). A call whose file, the config or its api's file asks is marked `asks`, so the run
//! renders it once collecting before it renders it for real.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, PipeCall, SourceFileId, SourceSpan};
use vc_parser::Node;
use vc_template::PipeRegistry;

use super::model_scores::{self, Asker};
use super::project::{self, Project, Source};
use super::uses::piece_refs;

/// The keys under which no call's request is rendered.
const UNASKED: [&str; 10] =
    ["expect", "save", "examples", "forEach", "tools", "until", "cleanup", "poll", "command", "script"];

pub fn check(project: &Project<'_>) -> Diagnostics {
    let pipes = PipeRegistry::builtin();
    let model = model_scores::model_apis(project);
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        let mut spans = Vec::new();
        unasked(source.root, &mut spans);
        spans.extend(model_requests(source, &model));
        let misplaced = spans.into_iter().flat_map(|span| asking(&pipes, source, span));
        diagnostics.extend(misplaced.map(unrendered));
        let named = asking(&pipes, source, source.root.span).into_iter();
        diagnostics.extend(named.filter_map(|call| unknown_api(project, source, call)));
    }
    diagnostics
}

/// Every asking pipe call written in `span` of `source`, once each.
pub fn asking<'a>(pipes: &PipeRegistry, source: &Source<'a>, span: SourceSpan) -> Vec<&'a PipeCall> {
    let mut references = Vec::new();
    source.pieces(span, &[]).for_each(|piece| piece_refs(piece, &mut references));
    let mut seen = HashSet::new();
    let calls = references.into_iter().flat_map(|reference| &reference.pipes);
    calls.filter(|call| pipes.get(&call.name).is_some_and(|def| def.asks) && seen.insert(call.span)).collect()
}

/// The full ID of each api a `paraphrase` names literally.
pub fn asked_apis(project: &Project<'_>) -> BTreeSet<String> {
    let pipes = PipeRegistry::builtin();
    let named = project.sources.iter().flat_map(|source| {
        let calls = asking(&pipes, source, source.root.span).into_iter();
        calls.filter_map(move |call| Some(source.resolve(call.args.first()?.as_str()?)))
    });
    named.collect()
}

/// The files that write an asking pipe anywhere.
pub fn asking_files(project: &Project<'_>) -> HashSet<SourceFileId> {
    let pipes = PipeRegistry::builtin();
    let asks = |source: &&Source<'_>| !asking(&pipes, source, source.root.span).is_empty();
    project.sources.iter().filter(asks).map(|source| source.file).collect()
}

/// Whether the call `node` of `source` may render an asking pipe: its file, the config or its
/// api's file writes one (`asking` is [`asking_files`]).
pub fn reaches(project: &Project<'_>, (source, node): (&Source<'_>, &Node), asking: &HashSet<SourceFileId>) -> bool {
    let Some(call) = project::text(node, "call") else { return false };
    let api = project.apis.get(&source.resolve(call)).map(|item| project.source(*item).file);
    let files = [Some(source.file), project.config().map(|config| config.file), api];
    files.into_iter().flatten().any(|file| asking.contains(&file))
}

/// The spans under `node` where no call's request is rendered.
fn unasked(node: &Node, spans: &mut Vec<SourceSpan>) {
    for entry in node.entries() {
        if UNASKED.contains(&entry.key.as_str()) {
            spans.push(entry.value.span);
        } else {
            unasked(&entry.value, spans);
        }
    }
    node.items().iter().for_each(|item| unasked(item, spans));
}

/// The span of each api of `source` that a model score, a simulated user or a paraphrase names.
fn model_requests(source: &Source<'_>, model: &BTreeMap<String, Asker>) -> Vec<SourceSpan> {
    let apis = project::list(source.root, "apis").iter().filter(|_| source.kind == FileKind::Api);
    let named = apis.filter(|api| project::text(api, "id").is_some_and(|id| model.contains_key(&source.full(id))));
    named.map(|api| api.span).collect()
}

/// V2225 at an asking pipe where no call's request is rendered.
fn unrendered(call: &PipeCall) -> Diagnostic {
    let message = format!("`{}` is written where no call's request is rendered", call.name);
    Diagnostic::new(Code::V2225, call.span, message)
        .label("not in a call's request")
        .help(format!("`{}` rewrites what a call sends; move it into the call's `vars`", call.name))
}

/// V2003 at an asking pipe whose api names no api.
fn unknown_api(project: &Project<'_>, source: &Source<'_>, call: &PipeCall) -> Option<Diagnostic> {
    let written = call.args.first()?.as_str()?;
    let full = source.resolve(written);
    let file = full.split('#').next().unwrap_or_default();
    if project.apis.contains_key(&full) || project.unreadable.contains(file) {
        return None;
    }
    let message = format!("unknown api `{full}`");
    let diagnostic = Diagnostic::new(Code::V2003, call.span, message).label("no api has this ID");
    Some(diagnostic.help(format!("`{}` names its api as `fileId#apiId`, such as `rewriters#mini`", call.name)))
}

#[cfg(test)]
#[path = "asks_tests.rs"]
mod tests;
