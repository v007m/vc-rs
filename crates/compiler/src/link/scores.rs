//! `expect.scores` entries (D1192–D1209), checked where they are written: on an api, a test, an
//! action (a step included), a `cache.verify` call, and a test's `defaults`. A key the entry's
//! scorer does not take is V2213; a scorer's required key left out, a `constraints` score with no
//! constraint, and `of` left out on an api without an `ai` block (or a call to one) are V1005; a
//! `mode` of another scorer is V2302. The values are checked in
//! [`score_values`](super::score_values). `scores` in a `poll.until` is V2213, with a fix that
//! removes it: a score judges the answer a call ends with. An entry whose scorer no built-in is
//! is [`plugin_scores`](super::plugin_scores)'.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, ScorerName};
use vc_parser::{Entry, Node};

use super::ai_reads::Answers;
use super::project::{self, Item, Project, Source};
use super::protocol_keys::{self, remove_fix};
use super::{saves, score_values};
use crate::{shape_check, shapes, suggest};

/// The keys every entry takes, whatever its scorer.
pub const OWN_KEYS: [&str; 4] = ["scorer", "of", "threshold", "weight"];

pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for (entry, answers) in answered(project, source) {
            diagnostics.extend(problems(&entry.value, answers));
        }
        diagnostics.extend(holders(source).into_iter().filter_map(|(holder, _)| polled(source, holder)));
    }
    diagnostics
}

/// Every `expect.scores` entry of `source`, each with what the api it scores answers with, when
/// that is known.
pub fn answered<'n>(project: &Project<'_>, source: &Source<'n>) -> Vec<(&'n Entry, Option<Answers>)> {
    let mut found = Vec::new();
    for (holder, is_api) in holders(source) {
        let answers = if is_api { Some(Answers::of(project, source, holder)) } else { called(project, source, holder) };
        let scores = holder.get("expect").map(scored).unwrap_or_default();
        found.extend(scores.iter().map(|entry| (entry, answers)));
    }
    found
}

/// Every `expect.scores` entry of `source`, for the lints.
pub fn entries<'n>(source: &Source<'n>) -> Vec<&'n Entry> {
    holders(source).into_iter().filter_map(|(holder, _)| holder.get("expect")).flat_map(scored).collect()
}

/// Every `expect.scores` entry of `source`, each with the api whose answer it scores: the api it
/// is written on, or the one its call reaches; `None` on a test's `defaults`.
pub fn subjects<'a>(project: &Project<'a>, source: &Source<'a>) -> Vec<(&'a Entry, Option<Item<'a>>)> {
    let mut found = Vec::new();
    for (holder, is_api) in holders(source) {
        let subject = if is_api { own(project, source, holder) } else { saves::called(project, (source, holder)) };
        let entries = holder.get("expect").map(scored).unwrap_or_default();
        found.extend(entries.iter().map(|entry| (entry, subject)));
    }
    found
}

/// The api `node` itself, by its ID.
fn own<'a>(project: &Project<'a>, source: &Source<'_>, node: &Node) -> Option<Item<'a>> {
    project.apis.get(&source.full(project::text(node, "id")?)).copied()
}

/// The maps of `source` that hold an `expect`, each with whether it is an api.
fn holders<'n>(source: &Source<'n>) -> Vec<(&'n Node, bool)> {
    let of = |key, kind| project::list(source.root, key).iter().filter(move |_| source.kind == kind);
    let mut found: Vec<(&Node, bool)> = of("apis", FileKind::Api).map(|api| (api, true)).collect();
    let callers = of("tests", FileKind::Test).chain(project::actions(source)).flat_map(protocol_keys::nested);
    found.extend(callers.map(|node| (node, false)));
    found.extend(of("tests", FileKind::Test).filter_map(|test| test.get("defaults")).map(|defaults| (defaults, false)));
    found
}

fn scored(expect: &Node) -> &[Entry] {
    expect.get("scores").map(Node::entries).unwrap_or_default()
}

/// What the api `node` calls answers with; `None` when it calls none.
fn called(project: &Project<'_>, source: &Source<'_>, node: &Node) -> Option<Answers> {
    let item = saves::called(project, (source, node))?;
    Some(Answers::of(project, project.source(item), item.node))
}

/// The problems of one entry, `node`, scoring an answer from `answers` when that is known. An
/// entry with no scorer the compiler knows is the shape check's error.
fn problems(node: &Node, answers: Option<Answers>) -> Vec<Diagnostic> {
    let Some(scorer) = project::text(node, "scorer").and_then(ScorerName::from_key) else { return Vec::new() };
    let mut found = strays(node, scorer);
    found.extend(missing(node, scorer));
    found.extend(unanswered(node, answers));
    found.extend(mode(node, scorer));
    found.extend(score_values::check(node, scorer));
    found
}

const NO_AI: &str = "a score on an api without an `ai` block";

/// V1005 at `node` when it leaves out `of` and scores an api without an `ai` block, which has no
/// answer to score by default.
pub fn unanswered(node: &Node, answers: Option<Answers>) -> Option<Diagnostic> {
    let unread = node.get("of").is_none() && answers.is_some_and(|answers| !answers.ai);
    unread.then(|| shape_check::missing_key(node, shapes::score_entry(), ("of", Some(NO_AI))))
}

/// V2213 at each key `scorer` does not take. A key no scorer takes is the shape check's error.
fn strays(node: &Node, scorer: ScorerName) -> Vec<Diagnostic> {
    let allowed = scorer.keys().allowed;
    let some_scorer = |key: &str| ScorerName::ALL.iter().any(|other| other.keys().allowed.contains(&key));
    let stray = |entry: &&Entry| !OWN_KEYS.contains(&entry.key.as_str()) && !allowed.contains(&entry.key.as_str());
    let strays = node.entries().iter().filter(stray).filter(|entry| some_scorer(&entry.key));
    strays.map(|entry| not_taken(entry, scorer)).collect()
}

fn not_taken(entry: &Entry, scorer: ScorerName) -> Diagnostic {
    let (key, name) = (entry.key.as_str(), scorer.key());
    Diagnostic::new(Code::V2213, entry.key_span, format!("`{key}` does not apply to a `{name}` score"))
        .label(format!("not a `{name}` key"))
        .help(format!(
            "remove `{key}`, or change the scorer; a `{name}` score's own keys are {}, and any score takes `of`, `threshold` and `weight`",
            suggest::quoted(scorer.keys().allowed)
        ))
}

/// V1005 at each of `scorer`'s required keys `node` leaves out, and at a `constraints` score
/// with no constraint: `loose` alone checks nothing.
fn missing(node: &Node, scorer: ScorerName) -> Vec<Diagnostic> {
    let subject = format!("a `{}` score", scorer.key());
    let absent = scorer.keys().required.iter().filter(|key| node.get(key).is_none());
    let mut found: Vec<Diagnostic> =
        absent.map(|key| shape_check::missing_key(node, shapes::score_entry(), (key, Some(&subject)))).collect();
    let constraints = scorer.keys().allowed.iter().filter(|key| **key != "loose");
    if scorer == ScorerName::Constraints && !constraints.into_iter().any(|key| node.get(key).is_some()) {
        let at = node.entries().first().map_or(node.span, |entry| entry.key_span);
        let diagnostic = Diagnostic::new(Code::V1005, at, format!("{subject} needs at least one constraint"));
        found.push(diagnostic.label("no constraint").help(
            "add one, such as `words: {min: 50, max: 120}` or `includes: [refund]`; `loose` only loosens the others",
        ));
    }
    found
}

/// V2302 at a `mode` the shape knows that `scorer` does not take (D1212), with its own modes.
fn mode(node: &Node, scorer: ScorerName) -> Option<Diagnostic> {
    let modes = scorer.keys().modes;
    let value = node.get("mode").filter(|_| !modes.is_empty())?;
    let text = value.as_str()?;
    let known = ScorerName::ALL.iter().any(|other| other.keys().modes.contains(&text));
    (known && !modes.contains(&text)).then(|| shape_check::unknown_word(value, text, modes))
}

/// V2213 at `scores` in `holder`'s `poll.until`, with the fix that removes it.
fn polled(source: &Source<'_>, holder: &Node) -> Option<Diagnostic> {
    let entry = holder.get("poll")?.get("until")?.entry("scores")?;
    let diagnostic = Diagnostic::new(Code::V2213, entry.key_span, "`scores` does not apply to `poll.until`")
        .label("not a polling check")
        .help("a score judges the answer a call ends with: move `scores` into the call's `expect`");
    Some(remove_fix(diagnostic, source, entry))
}

#[cfg(test)]
#[path = "scores_tests.rs"]
mod tests;
