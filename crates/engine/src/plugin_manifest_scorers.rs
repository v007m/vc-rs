//! A manifest's `scorers` (D1395): the scorers a scorer plugin adds, each a name, the kind of
//! value it scores, its default threshold, its deadline, whether its verdicts are cached, and the
//! inline JSON Schema an entry's own keys must fit.
//!
//! ```yaml
//! scorers:
//!   - name: toxicity
//!     of: text
//!     threshold: 0.5
//!     timeout: 5s
//!     cache: true
//!     schema: {type: object, properties: {attributes: {type: array}}}
//! ```
//!
//! A name is a camelCase word that is no built-in scorer and not `plugin`; it may be the plugin's
//! own ID (D1396). Another plugin's scorer of the same name is refused when the plugin is added
//! ([`clash`]).

use std::time::Duration;

use serde_json::{Number, Value as Json};
use vc_interfaces::{PluginKind, PluginScorer, SCORER_TIMEOUT};
use vc_model::{PluginScorerOf, ScorerName};
use vc_parser::{Node, Value};

use crate::plugin_lock::Locked;
use crate::plugin_manifest_types::{clash_in, schema};

/// The name an entry's plugin facet keeps (D1396).
const RESERVED: &str = "plugin";

/// The shortest and longest `timeout` a scorer takes.
const TIMEOUTS: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(300));

/// The `scorers` of a manifest of `kind`.
///
/// # Errors
///
/// What is wrong: `scorers` on a plugin that is not a scorer plugin, none on one that is, or a
/// scorer that is listed twice or whose name, `of`, `threshold`, `timeout`, `cache` or schema is
/// wrong.
pub fn scorers(node: Option<&Node>, kind: PluginKind) -> Result<Vec<PluginScorer>, String> {
    if kind != PluginKind::Scorer {
        return node.map_or(Ok(Vec::new()), |_| Err(not_a_scorer(kind)));
    }
    let list = node.ok_or_else(|| "a scorer plugin lists no `scorers`".to_owned())?;
    if !matches!(list.value, Value::Seq(_)) {
        return Err(format!("`scorers` is {}, not a list", list.kind_name()));
    }
    let mut read: Vec<PluginScorer> = Vec::new();
    for item in list.items() {
        let scorer = one(item)?;
        if read.iter().any(|known| known.name == scorer.name) {
            return Err(format!("it lists the scorer `{}` twice", scorer.name));
        }
        read.push(scorer);
    }
    if read.is_empty() { Err("a scorer plugin lists no `scorers`".to_owned()) } else { Ok(read) }
}

fn not_a_scorer(kind: PluginKind) -> String {
    let kind = vc_compiler::article(kind.name());
    format!("it is {kind} plugin and lists `scorers`; only a scorer plugin adds scorers")
}

/// One `{name, of, threshold, timeout, cache, schema}` item.
fn one(item: &Node) -> Result<PluginScorer, String> {
    let name = item.get("name").and_then(Node::as_str).ok_or_else(|| "a `scorers` item has no `name`".to_owned())?;
    taken(name)?;
    let kinds = PluginScorerOf::ALL.map(|of| format!("`{}`", of.word())).join(", ");
    let kinds = format!("not one of {kinds}");
    Ok(PluginScorer {
        name: name.to_owned(),
        of: read(item, (name, "of", &kinds), of_kind)?.unwrap_or_default(),
        threshold: read(item, (name, "threshold", "not a number from 0 to 1"), threshold)?,
        timeout: read(item, (name, "timeout", "not a duration from 1s to 5m"), timeout)?.unwrap_or(SCORER_TIMEOUT),
        cache: read(item, (name, "cache", "not true or false"), flag)?.unwrap_or(true),
        schema: schema(item, ("scorer", name))?,
    })
}

/// `item`'s `key`, as `parse` reads it; none when it is left out.
///
/// # Errors
///
/// When `parse` cannot read it: the scorer `name` has `key: <written>`, then `not`.
fn read<T>(
    item: &Node,
    (name, key, not): (&str, &str, &str),
    parse: fn(&Node) -> Option<T>,
) -> Result<Option<T>, String> {
    let Some(node) = item.get(key) else { return Ok(None) };
    parse(node).map(Some).ok_or_else(|| {
        let written = node.as_scalar().map_or_else(|| node.kind_name().to_owned(), |scalar| scalar.text.clone());
        format!("its scorer `{name}` has `{key}: {written}`, {not}")
    })
}

fn of_kind(node: &Node) -> Option<PluginScorerOf> {
    node.as_str().and_then(PluginScorerOf::from_word)
}

/// A number from 0 to 1.
fn threshold(node: &Node) -> Option<Number> {
    let Json::Number(number) = vc_compiler::to_json(node) else { return None };
    number.as_f64().is_some_and(|value| (0.0..=1.0).contains(&value)).then_some(number)
}

/// A duration from 1s to 5m.
fn timeout(node: &Node) -> Option<Duration> {
    let parsed = vc_template::parse_duration(node.as_str()?, node.span).ok()?.get();
    (TIMEOUTS.0..=TIMEOUTS.1).contains(&parsed).then_some(parsed)
}

fn flag(node: &Node) -> Option<bool> {
    match vc_compiler::to_json(node) {
        Json::Bool(flag) => Some(flag),
        _ => None,
    }
}

/// Why `name` cannot name a plugin scorer, if it cannot.
fn taken(name: &str) -> Result<(), String> {
    if !vc_compiler::is_camel_id(name) {
        return Err(format!("its scorer `{name}` is not a camelCase word, such as `{}`", vc_compiler::camel_id(name)));
    }
    if ScorerName::from_key(name).is_some() {
        return Err(format!("its scorer `{name}` is a built-in scorer"));
    }
    if name == RESERVED {
        return Err(format!("its scorer `{name}` is a name vc keeps for plugin scores"));
    }
    Ok(())
}

/// Why the plugin `id` with `scorers` cannot be added beside the `locked` plugins: another of
/// them adds a scorer of the same name.
///
/// # Errors
///
/// The first clash, with how to resolve it.
pub fn clash(id: &str, scorers: &[PluginScorer], locked: &[Locked]) -> Result<(), String> {
    let names: Vec<&str> = scorers.iter().map(|scorer| scorer.name.as_str()).collect();
    clash_in((id, "scorer", &names), locked, |other| &other.scorers)
}

#[cfg(test)]
#[path = "plugin_manifest_scorers_tests.rs"]
mod tests;
