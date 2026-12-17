//! V2221 (D1234): `${prompt…}` is bound only in the request of an api a model score names, and
//! only while the score asks it. The per-file stage gives the root to every api and reports it
//! anywhere else; this check reports it in an api no `judge` or `embedding` score names, and a
//! step, test, load mix entry or `cleanup` that calls an api one does name, since that call would
//! go out with its prompt unbound.

use std::collections::BTreeMap;

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Namespace, ScorerName};
use vc_parser::Node;

use super::project::{self, Project, Source};
use super::uses;
use super::{model_scores, refs};

pub fn check(project: &Project<'_>) -> Diagnostics {
    let named = model_scores::model_apis(project);
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        diagnostics.extend(unbound(source, &named));
        for node in refs::callers(source) {
            let cleanup = node.get("cleanup").and_then(|cleanup| cleanup.get("call"));
            let calls = node.get("call").into_iter().chain(cleanup);
            diagnostics.extend(calls.filter_map(|call| called(source, call, &named)));
        }
    }
    diagnostics
}

/// V2221 at each `${prompt…}` in an api of `source` that no model score names.
fn unbound(source: &Source<'_>, named: &BTreeMap<String, ScorerName>) -> Vec<Diagnostic> {
    let apis = project::list(source.root, "apis").iter().filter(|_| source.kind == FileKind::Api);
    let free = apis.filter(|api| project::text(api, "id").is_none_or(|id| !named.contains_key(&source.full(id))));
    let spans: Vec<_> = free.map(|api| api.span.byte_range()).collect();
    let prompts = uses::references(source, Namespace::Prompt).into_iter();
    let inside = prompts.filter(|reference| spans.iter().any(|span| span.contains(&reference.span.byte_range().start)));
    inside
        .map(|reference| {
            Diagnostic::new(Code::V2221, reference.span, "`prompt` is read in an api no model score names")
                .label("never bound")
                .help("`prompt` holds what a `judge` or `embedding` score sends: name this api in a score's `judge` or `api`, or write its request with its own vars")
        })
        .collect()
}

/// V2221 at `call` when it names an api a model score names.
fn called(source: &Source<'_>, call: &Node, named: &BTreeMap<String, ScorerName>) -> Option<Diagnostic> {
    let full = source.resolve(call.as_str()?);
    let scorer = named.get(&full)?.key();
    let message = format!("`{full}` is the api of a `{scorer}` score, which only the score calls");
    let diagnostic = Diagnostic::new(Code::V2221, call.span, message).label("its `prompt` would be unbound");
    Some(diagnostic.help(format!(
        "a `{scorer}` score calls its api with the prompt it builds; call the api under test here, and score its answer in `expect.scores`"
    )))
}
