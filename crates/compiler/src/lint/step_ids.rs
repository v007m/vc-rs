//! V4001 for step IDs: an action ID in a test file that is not camelCase, with the rename (and
//! every `step.<id>` that reads it) as the fix (D1634).

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{Namespace, SourceSpan};
use vc_parser::Node;

use super::item_ids::respelled;
use super::{Lint, LintCx};
use crate::link::{self, Source};
use crate::naming;

/// V4001: step IDs, the IDs of the actions in a test file's blocks and its tests' steps.
pub struct StepIds;

impl Lint for StepIds {
    fn code(&self) -> Code {
        Code::V4001
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let actions = cx.test_files().flat_map(|source| link::actions(source).into_iter().map(move |at| (source, at)));
        actions.filter_map(|(source, action)| badly_named(cx, source, action)).collect()
    }
}

/// The warning for an action whose ID is not camelCase.
fn badly_named(cx: &LintCx<'_, '_>, source: &Source<'_>, action: &Node) -> Option<Diagnostic> {
    let node = action.get("id")?;
    let id = node.as_scalar()?.text.as_str();
    if naming::is_camel_id(id) {
        return None;
    }
    let message = format!("step ID `{id}` is not camelCase");
    let diagnostic = Diagnostic::new(Code::V4001, node.span, message).label("rename it");
    let better = naming::camel_id(id);
    if !naming::is_camel_id(&better) {
        return Some(diagnostic.help("step IDs are camelCase letters and digits"));
    }
    let diagnostic = diagnostic.help(format!("step IDs are camelCase: `{better}`"));
    let Some(edits) = rename_edits(cx, source, (action, node, &better)) else { return Some(diagnostic) };
    if better.eq_ignore_ascii_case(id) {
        return Some(diagnostic.fix(Fix::certain(format!("Write `{better}`"), edits)));
    }
    Some(diagnostic.fix(Fix::suggested(format!("Rename `{id}` to `{better}`"), edits)))
}

/// The edits that rename the step: its ID and every `step.<id>` in its scope, the test it is in
/// or, for a lifecycle action, the file. `None` when that is not safe: a test or action of the
/// file has the new ID (IDs are unique in a file, V2001), or the ID is written somewhere no
/// exact reference covers (a `var.<id>` that reads what it saved, a comment).
fn rename_edits(
    cx: &LintCx<'_, '_>,
    source: &Source<'_>,
    (action, node, better): (&Node, &Node, &str),
) -> Option<Vec<TextEdit>> {
    let id = node.as_str()?;
    let scope = scope(source, action);
    let tests = link::list(source.root, "tests").iter();
    if link::actions(source).into_iter().chain(tests).any(|other| link::text(other, "id") == Some(better)) {
        return None;
    }
    let mut refs = Vec::new();
    source.pieces(scope, &[]).for_each(|piece| link::piece_refs(piece, &mut refs));
    let reads = |reference: &&vc_model::Reference| match reference.ns {
        Namespace::Step(sym) => cx.project.strings.resolve(sym) == Some(id),
        _ => false,
    };
    let exact: Vec<SourceSpan> = refs.into_iter().filter(reads).map(|reference| reference.root_span).collect();
    let written = source.text.get(scope.byte_range()).map_or(0, |text| words(text, id));
    if exact.iter().any(|span| span.byte_range().len() != id.len()) || written != exact.len() + 1 {
        return None;
    }
    let mut edits = vec![respelled(source, node, better)];
    edits.extend(exact.into_iter().map(|span| TextEdit::replace(span, better)));
    Some(edits)
}

/// The span the action's ID is read in: the test that holds it, else the whole file.
fn scope(source: &Source<'_>, action: &Node) -> SourceSpan {
    let tests = link::list(source.root, "tests").iter();
    tests.map(|test| test.span).find(|test| inside(action.span, *test)).unwrap_or(source.root.span)
}

const fn inside(span: SourceSpan, outer: SourceSpan) -> bool {
    outer.start.offset <= span.start.offset && span.end.offset <= outer.end.offset
}

/// How often `id` is written in `text` as a whole word, not as part of a longer name.
fn words(text: &str, id: &str) -> usize {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let ends = |at: usize| text.get(at..).and_then(|rest| rest.chars().next()).is_none_or(|c| !part(c));
    let starts = |at: usize| text.get(..at).and_then(|before| before.chars().next_back()).is_none_or(|c| !part(c));
    text.match_indices(id).filter(|(at, _)| starts(*at) && ends(at + id.len())).count()
}
