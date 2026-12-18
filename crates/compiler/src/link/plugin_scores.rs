//! An `expect.scores` entry whose `scorer` is a camelCase word but no built-in scorer names a
//! scorer a plugin adds (D1399), so the shape check lets it through with its own keys. Here, a
//! scorer no plugin adds is V2302, with the close built-in or added scorer as its fix; any
//! `${secret.X}` in the entry is V2327, since a plugin is sent its inputs masked (D1400); a
//! scorer whose plugin a run cannot use, and that the config's `plugins:` does not list, is
//! V5120; the entry's own keys are held to a ready plugin's schema (V2328); and `of` left out
//! where the scorer reads no default, or on an api without an `ai` block, is V1005.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{Namespace, PluginScorerOf, Reference, ScorerName, Segment, TemplateValue};
use vc_parser::{Entry, Node};

use super::ai_reads::Answers;
use super::plugin_schema::{Schemas, faults, located};
use super::project::{Project, Source};
use super::{build, plugin_types, score_values, scores};
use crate::{PluginScorerInput, PluginScorers, TypeState, shape_check, shapes};

/// What V2302 says a scorer no plugin adds needs.
const ADD_HELP: &str = "a plugin scorer needs `vc plugin add <source>`";

/// The schemas of the scorers a ready plugin adds.
fn schemas(scorers: &PluginScorers) -> Schemas {
    let ready = scorers.iter().filter(|(_, added)| added.state == TypeState::Ready);
    Schemas::of(ready.filter_map(|(name, added)| Some((name, added.schema.as_ref()?))))
}

/// What every entry is checked against: the project, its ready scorers' schemas and the plugins
/// its config lists.
struct Plugged<'p, 'a> {
    project: &'p Project<'a>,
    schemas: Schemas,
    listed: Vec<&'a str>,
}

/// One entry: its file, its label and map, and the scorer it names.
struct Scored<'s, 'n> {
    source: &'s Source<'n>,
    entry: &'n Entry,
    name: &'n str,
}

/// Every entry whose scorer no built-in is, against the scorers plugins add.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let schemas = schemas(&project.plugin_scorers);
    let plugged = Plugged { project, schemas, listed: plugin_types::listed(project) };
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for (entry, answers) in scores::answered(project, source) {
            diagnostics.extend(plugged.problems(source, entry, answers));
        }
    }
    diagnostics
}

impl Plugged<'_, '_> {
    /// The problems of `entry` when its scorer is a camelCase word no built-in is; none for any
    /// other, which [`scores`] or the shape check reports.
    fn problems<'n>(&self, source: &Source<'n>, entry: &'n Entry, answers: Option<Answers>) -> Vec<Diagnostic> {
        let node = &entry.value;
        let Some(written) = node.get("scorer") else { return Vec::new() };
        let Some(name) = written.as_str().filter(|name| plugged(name)) else { return Vec::new() };
        let Some(added) = self.project.plugin_scorers.get(name) else { return vec![self.unknown(written, name)] };
        let scored = Scored { source, entry, name };
        let mut found = masked(&scored);
        found.extend(unread(node, (name, added.of), answers));
        found.extend(score_values::check(node, ScorerName::Plugin));
        match self.unusable(written, (name, added)) {
            Some(unusable) => found.push(unusable),
            None => found.extend(self.breaks(&scored, added)),
        }
        found
    }

    /// V2302 at `written`, a scorer neither built in nor added, with the close one as its fix.
    fn unknown(&self, written: &Node, name: &str) -> Diagnostic {
        let mut words: Vec<&str> = ScorerName::ALL.iter().map(|scorer| scorer.key()).collect();
        words.extend(self.project.plugin_scorers.keys().map(String::as_str));
        let diagnostic = shape_check::unknown_word(written, name, &words);
        if diagnostic.fixes.is_empty() { diagnostic.help(ADD_HELP) } else { diagnostic }
    }

    /// V5120 at `written` when a run cannot use the scorer's plugin and the config does not list
    /// it: its keys go unchecked, and a run gives the score `error` (V5118).
    fn unusable(&self, written: &Node, (name, added): (&str, &PluginScorerInput)) -> Option<Diagnostic> {
        let PluginScorerInput { plugin, state, .. } = added;
        if *state == TypeState::Ready || self.listed.contains(&plugin.as_str()) {
            return None;
        }
        let message = format!("a run cannot use plugin `{plugin}`, which adds scorer `{name}`: {}", state.reason());
        let diagnostic = Diagnostic::new(Code::V5120, written.span, message)
            .label("its keys are not checked")
            .note("the run goes on; the score is `error` (V5118)");
        Some(diagnostic.help(format!("list it in `plugins:` in vibranium.config.yaml: `- id: {plugin}`")))
    }

    /// V2328 for each way the entry's own keys break the scorer's schema, but at a templated
    /// value or under one; an entry that writes none is checked as `{}`.
    fn breaks(&self, scored: &Scored<'_, '_>, added: &PluginScorerInput) -> Vec<Diagnostic> {
        let Some(schema) = self.schemas.get(scored.name) else { return Vec::new() };
        let config = TemplateValue::Map(build::score_config(scored.source, &scored.entry.value));
        faults(schema, &config).into_iter().map(|(at, reason)| broken(scored, (&added.plugin, &at, &reason))).collect()
    }
}

/// Whether `name` is written as a scorer a plugin adds: a camelCase word no built-in is.
fn plugged(name: &str) -> bool {
    ScorerName::from_key(name).is_none() && crate::is_camel_id(name)
}

/// V2328 at the value the pointer `at` names in the entry, else at its `scorer`.
fn broken(scored: &Scored<'_, '_>, (plugin, at, reason): (&str, &str, &str)) -> Diagnostic {
    let (node, name, label) = (&scored.entry.value, scored.name, &scored.entry.key);
    let value = located(node, at).filter(|_| !at.is_empty());
    let span = value.or_else(|| node.get("scorer")).map_or(node.span, |found| found.span);
    let place = if at.is_empty() { String::new() } else { format!(" at `{at}`") };
    let message = format!("the `{label}` score does not fit plugin `{plugin}`'s `{name}` schema{place}: {reason}");
    Diagnostic::new(Code::V2328, span, message)
        .label("does not fit the schema")
        .help(format!("write the entry's keys as the `{name}` schema in plugin `{plugin}`'s manifest asks"))
}

/// V2327 at each `${secret.X}` in the entry, `of` included: a plugin is sent its inputs masked,
/// so the secret would reach it as `••••` (D1400).
fn masked(scored: &Scored<'_, '_>) -> Vec<Diagnostic> {
    let entries = scored.entry.value.entries().iter();
    let values: Vec<TemplateValue> = entries.map(|entry| build::setting(scored.source, &entry.value)).collect();
    let references = values.iter().flat_map(TemplateValue::references);
    let secrets = references.filter(|reference| reference.ns == Namespace::Secret);
    secrets.map(|reference| secret(reference, scored.name)).collect()
}

/// V2327 at `reference`, a secret in an entry of the plugin scorer `name`.
fn secret(reference: &Reference, name: &str) -> Diagnostic {
    let secret = match reference.path.segments.first() {
        Some(Segment::Key(secret)) => format!("`${{secret.{secret}}}`"),
        _ => "a secret".to_owned(),
    };
    let message = format!("{secret} would reach plugin scorer `{name}` masked as ••••");
    Diagnostic::new(Code::V2327, reference.span, message).label("a plugin is sent its inputs masked").help(
        "to give a plugin a credential, list it under `permissions.secrets` in its manifest and read it with `secrets/get`",
    )
}

/// V1005 at `node` when it leaves out `of` and the scorer reads no default (it scores a value,
/// an image or audio), or reads the answer's text or tool calls on an api without an `ai` block.
fn unread(node: &Node, (name, of): (&str, PluginScorerOf), answers: Option<Answers>) -> Option<Diagnostic> {
    if of.field().is_some() || node.get("of").is_some() {
        return scores::unanswered(node, answers);
    }
    let noun = NOUNS.iter().find(|(kind, _)| *kind == of).map_or("a value", |(_, noun)| noun);
    let subject = format!("a `{name}` score, whose plugin scores {noun},");
    Some(shape_check::missing_key(node, shapes::score_entry(), ("of", Some(&subject))))
}

/// What a scorer that reads no default scores, as a message names it.
const NOUNS: [(PluginScorerOf, &str); 3] =
    [(PluginScorerOf::Value, "a value"), (PluginScorerOf::Image, "an image"), (PluginScorerOf::Audio, "audio")];

#[cfg(test)]
#[path = "plugin_scores_tests.rs"]
mod tests;
