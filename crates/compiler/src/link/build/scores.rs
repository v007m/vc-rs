//! `expect.scores` as checks (D1192): one per label, kind `scores`, merged by label as a `cel`
//! check is. An entry that leaves out `of` scores its scorer's default (D1196). An entry whose
//! scorer a plugin adds names the plugin, and its own keys go to it as they are (D1407).

use indexmap::IndexMap;
use serde_json::Number;
use vc_model::{
    Matcher, Namespace, Part, PluginScoreRef, Reference, ScoreSpec, ScorerName, SourceSpan, Template, TemplateValue,
};
use vc_parser::Node;

use super::expect::path;
use super::read;
use crate::PluginScorers;
use crate::link::project;
use crate::link::project::Source;
use crate::link::scores::OWN_KEYS;

/// Each entry under `node`, an `expect.scores` of `source`, as its label, its matcher and where
/// it was written. An entry with no scorer the compiler knows, built in or in `scorers`, is left
/// out: link reports it.
pub fn read(at: (&Source<'_>, &PluginScorers), node: Option<&Node>) -> Vec<(String, Matcher, SourceSpan)> {
    let entries = node.map(Node::entries).unwrap_or_default();
    let read = |entry: &vc_parser::Entry| Some((entry.key.clone(), spec(at, &entry.value)?, entry.value.span));
    entries.iter().filter_map(read).collect()
}

fn spec((source, scorers): (&Source<'_>, &PluginScorers), node: &Node) -> Option<Matcher> {
    let written = project::text(node, "scorer")?;
    let (scorer, plugin) = ScorerName::from_key(written).map_or_else(
        || {
            let added = scorers.get(written)?;
            let plugin = PluginScoreRef { plugin: added.plugin.clone(), name: written.to_owned(), of: added.of };
            Some((ScorerName::Plugin, Some(plugin)))
        },
        |scorer| Some((scorer, None)),
    )?;
    let field = plugin.as_ref().map_or_else(|| scorer.keys().of, |plugin| plugin.of.field());
    let of = node.get("of").map_or_else(|| default_of(field, node.span), |of| read::setting(source, of));
    Some(Matcher::Score(Box::new(ScoreSpec {
        scorer,
        of,
        config: config(source, node),
        threshold: number(source, node.get("threshold")),
        weight: number(source, node.get("weight")).unwrap_or_else(|| Number::from(1)),
        model: None,
        plugin,
    })))
}

/// The values `node`, a score entry of `source`, writes besides the keys every entry takes: its
/// scorer's settings, as a scorer plugin is sent them.
pub fn config(source: &Source<'_>, node: &Node) -> IndexMap<String, TemplateValue> {
    let config = node.entries().iter().filter(|entry| !OWN_KEYS.contains(&entry.key.as_str()));
    config.map(|entry| (entry.key.clone(), read::setting(source, &entry.value))).collect()
}

/// `${response.ai.text}` or `${response.ai.toolCalls}`, as the scorer reads by default (its
/// `field`), spanning the entry; null for a scorer with no default.
fn default_of(field: Option<&str>, span: SourceSpan) -> TemplateValue {
    let Some(field) = field else { return TemplateValue::Null };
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
