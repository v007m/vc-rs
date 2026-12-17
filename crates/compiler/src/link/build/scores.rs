//! `expect.scores` as checks (D1192): one per label, kind `scores`, merged by label as a `cel`
//! check is. An entry that leaves out `of` scores its scorer's default (D1196).

use serde_json::Number;
use vc_model::{Matcher, Namespace, Part, Reference, ScoreSpec, ScorerName, SourceSpan, Template, TemplateValue};
use vc_parser::Node;

use super::expect::path;
use super::read;
use crate::link::project;
use crate::link::project::Source;

/// The keys every entry takes; the others are its scorer's own.
const OWN_KEYS: [&str; 4] = ["scorer", "of", "threshold", "weight"];

/// Each entry under `node`, an `expect.scores`, as its label, its matcher and where it was written.
/// An entry with no scorer the compiler knows is left out: link reports it.
pub fn read(source: &Source<'_>, node: Option<&Node>) -> Vec<(String, Matcher, SourceSpan)> {
    let entries = node.map(Node::entries).unwrap_or_default();
    let read = |entry: &vc_parser::Entry| Some((entry.key.clone(), spec(source, &entry.value)?, entry.value.span));
    entries.iter().filter_map(read).collect()
}

fn spec(source: &Source<'_>, node: &Node) -> Option<Matcher> {
    let scorer = ScorerName::from_key(project::text(node, "scorer")?)?;
    let of = node.get("of").map_or_else(|| default_of(scorer, node.span), |of| read::setting(source, of));
    let config = node.entries().iter().filter(|entry| !OWN_KEYS.contains(&entry.key.as_str()));
    Some(Matcher::Score(Box::new(ScoreSpec {
        scorer,
        of,
        config: config.map(|entry| (entry.key.clone(), read::setting(source, &entry.value))).collect(),
        threshold: number(source, node.get("threshold")),
        weight: number(source, node.get("weight")).unwrap_or_else(|| Number::from(1)),
    })))
}

/// `${response.ai.text}` or `${response.ai.toolCalls}`, as the scorer reads by default, spanning
/// the entry; null for a scorer with no default.
fn default_of(scorer: ScorerName, span: SourceSpan) -> TemplateValue {
    let Some(field) = scorer.keys().of else { return TemplateValue::Null };
    let (args, pipes) = (Vec::new(), Vec::new());
    let reference =
        Reference { ns: Namespace::Response, path: path(field), args, pipes, span, root_span: span, bare: false };
    TemplateValue::String(Template { parts: vec![Part::Ref(reference)] })
}

/// The literal number at `node`; anything else is reported in link (V2302).
fn number(source: &Source<'_>, node: Option<&Node>) -> Option<Number> {
    match read::value(source, node?)? {
        TemplateValue::Number(number) => Some(number),
        _ => None,
    }
}

#[cfg(test)]
#[path = "scores_tests.rs"]
mod tests;
