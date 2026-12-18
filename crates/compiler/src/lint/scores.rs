//! V4024: an `expect.scores` entry with a `threshold` beside a literal `weight: 0`. Such an entry
//! is measured only and never fails its call, so the threshold gates nothing (D1151, D1195).
//! Either key may be the one meant, so there is no fix. V4025: a `judge` score whose judge sends
//! the same literal `body.model` to the same host as the api it scores; judges prefer answers
//! like their own (D1251). Only the author knows which judge to use instead, so there is no fix
//! either.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::ScorerName;
use vc_parser::{Entry, Node};

use super::{Lint, LintCx};
use crate::link::{self, Item, Project, Source};

/// Reports each `threshold` an entry's `weight: 0` keeps from gating.
pub struct IdleThresholds;

impl Lint for IdleThresholds {
    fn code(&self) -> Code {
        Code::V4024
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let entries = cx.project.sources.iter().flat_map(link::score_entries);
        entries.filter_map(|entry| idle(&entry.value)).collect()
    }
}

/// V4024 at `node`'s `threshold` when its `weight` is a literal 0.
fn idle(node: &Node) -> Option<Diagnostic> {
    let threshold: &Entry = node.entry("threshold")?;
    let weight = node.get("weight").filter(|weight| zero(weight))?;
    let diagnostic = Diagnostic::new(Code::V4024, threshold.key_span, "`threshold` beside `weight: 0` gates nothing")
        .label("never fails the call")
        .secondary(weight.span, "measured only");
    Some(diagnostic.help("remove `weight: 0` to gate, or `threshold` to measure only"))
}

/// Reports each `judge` score that grades with the model it judges.
pub struct SelfJudges;

impl Lint for SelfJudges {
    fn code(&self) -> Code {
        Code::V4025
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let project = cx.project;
        let scored = |source| link::score_subjects(project, source).into_iter().map(move |found| (source, found));
        let entries = project.sources.iter().flat_map(scored);
        entries
            .filter_map(|(source, (entry, subject))| self_judged(project, (source, &entry.value), subject?))
            .collect()
    }
}

/// V4025 at the `judge` of `node`, an entry in `source` scoring `subject`, when the judge sends the
/// same model to the same host. A judge that is the api it scores is already an error: its call
/// is a step's (V2221) or it has `expect` (V2219).
fn self_judged(project: &Project<'_>, (source, node): (&Source<'_>, &Node), subject: Item<'_>) -> Option<Diagnostic> {
    let judged = link::text(node, "scorer").and_then(ScorerName::from_key) == Some(ScorerName::Judge);
    let written = node.get("judge").filter(|_| judged)?;
    let judge = *project.apis.get(&source.resolve(written.as_str()?))?;
    let model = model_at(project, judge).filter(|model| model_at(project, subject).as_ref() == Some(model))?;
    let message = format!("the judge sends `{}` to `{}`, as the api it scores does", model.0, model.1);
    let diagnostic = Diagnostic::new(Code::V4025, written.span, message).label("grades its own answers");
    Some(
        diagnostic.help(
            "judges prefer answers like their own: judge with a model of another family, pinned to a dated snapshot",
        ),
    )
}

/// The literal `body.model` the api `item` sends, and the host of its literal url.
fn model_at(project: &Project<'_>, item: Item<'_>) -> Option<(String, String)> {
    let literal = |node: &Node| node.as_str().filter(|text| !text.contains("${")).map(str::to_owned);
    let model = literal(item.node.get("body")?.get("model")?)?;
    let path = item.node.get("path").and_then(literal).filter(|path| path.contains("://"));
    let url = path.or_else(|| project.source(item).root.get("baseUrl").and_then(literal))?;
    Some((model, link::host_of(&url)?))
}

fn zero(node: &Node) -> bool {
    node.as_scalar().and_then(|scalar| scalar.text.parse::<f64>().ok()) == Some(0.0)
}

#[cfg(test)]
#[path = "scores_tests.rs"]
mod tests;
