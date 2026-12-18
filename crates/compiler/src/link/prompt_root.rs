//! V2221 (D1234, D1371): `${prompt…}` is bound only in the request of an api a model score or a
//! loop's simulated user names, and only while it asks it. The per-file stage gives the root to
//! every api and reports it anywhere else; this check reports it in an api no `judge` or
//! `embedding` score and no `loop.user` names, and a step, test, load mix entry or `cleanup` that
//! calls an api one does name, since that call would go out with its prompt unbound.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Namespace};
use vc_parser::Node;

use super::model_scores::ModelApis;
use super::project::{self, Project, Source};
use super::refs;
use super::uses;

pub fn check(project: &Project<'_>, named: &ModelApis) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        diagnostics.extend(unbound(source, named));
        if named.is_empty() {
            continue;
        }
        for node in refs::callers(source) {
            let cleanup = node.get("cleanup").and_then(|cleanup| cleanup.get("call"));
            let calls = node.get("call").into_iter().chain(cleanup);
            diagnostics.extend(calls.filter_map(|call| called(source, call, named)));
        }
    }
    diagnostics
}

/// V2221 at each `${prompt…}` in an api of `source` that no model score names.
fn unbound(source: &Source<'_>, named: &ModelApis) -> Vec<Diagnostic> {
    if source.kind != FileKind::Api {
        return Vec::new();
    }
    let prompts = uses::references(source, Namespace::Prompt);
    if prompts.is_empty() {
        return Vec::new();
    }
    let free = |api: &&Node| project::text(api, "id").is_none_or(|id| !named.contains_key(&source.full(id)));
    let spans: Vec<_> =
        project::list(source.root, "apis").iter().filter(free).map(|api| api.span.byte_range()).collect();
    let inside = prompts
        .into_iter()
        .filter(|reference| spans.iter().any(|span| span.contains(&reference.span.byte_range().start)));
    inside
        .map(|reference| {
            Diagnostic::new(Code::V2221, reference.span, "`prompt` is read in an api no model score names")
                .label("never bound")
                .help("`prompt` holds what a `judge` or `embedding` score or a simulated user sends: name this api in a score's `judge` or `api` or a `loop.user.api`, or write its request with its own vars")
        })
        .collect()
}

/// V2221 at `call` when it names an api a model score or a simulated user names.
fn called(source: &Source<'_>, call: &Node, named: &ModelApis) -> Option<Diagnostic> {
    let full = source.resolve(call.as_str()?);
    let who = named.get(&full)?.who();
    let message = format!("`{full}` is the api of {who}, which only it calls");
    let diagnostic = Diagnostic::new(Code::V2221, call.span, message).label("its `prompt` would be unbound");
    Some(diagnostic.help(format!(
        "{who} calls its api with the prompt it builds; call the api under test here, and score its answer in `expect.scores`"
    )))
}
