//! An api `type` that is a lowercase word but no built-in type names a type a plugin adds
//! (D1165), so the shape check lets it through with its block. Here, a type no plugin adds is
//! V2302, with the close built-in or added type as its fix; a type whose plugin a run cannot
//! use, and that the config's `plugins:` does not list (the engine warns about one it does), is
//! V5120; and the block of a ready one is held to what its plugin takes ([`plugin_blocks`]).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::FileKind;
use vc_parser::Node;

use super::plugin_blocks::{self, Schemas};
use super::project;
use super::project::Project;
use crate::shape_check;
use crate::shapes::PROTOCOLS;
use crate::{PluginTypeInput, TypeState};

/// What V2302 says a type no plugin adds needs.
const ADD_HELP: &str = "a plugin type needs `vc plugin add <source>`";

/// Every api file's `type` and its apis' own, against the built-in types and those plugins add,
/// and every api of an added type against its plugin.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut words: Vec<&str> = PROTOCOLS.to_vec();
    words.extend(project.plugin_types.keys().map(String::as_str));
    let listed = listed(project);
    let schemas = Schemas::of(&project.plugin_types);
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Api) {
        for node in std::iter::once(source.root).chain(project::list(source.root, "apis")) {
            diagnostics.extend(unknown(node, &words));
            diagnostics.extend(unusable(project, node, &listed));
        }
        diagnostics.extend(plugin_blocks::check(project, source, &schemas));
    }
    diagnostics
}

/// The IDs of the plugins the config's `plugins:` lists.
fn listed<'p>(project: &Project<'p>) -> Vec<&'p str> {
    let items = project.config().map(|config| project::list(config.root, "plugins")).unwrap_or_default();
    items.iter().filter_map(|item| project::text(item, "id")).collect()
}

/// V2302 for `node`'s `type` when it is a word that names neither a built-in type nor one a
/// plugin adds; any other value is the shape check's.
fn unknown(node: &Node, words: &[&str]) -> Option<Diagnostic> {
    let written = node.get("type")?;
    let text = written.as_str().filter(|text| crate::is_lower_word(text, false) && !words.contains(text))?;
    let diagnostic = shape_check::unknown_word(written, text, words);
    Some(if diagnostic.fixes.is_empty() { diagnostic.help(ADD_HELP) } else { diagnostic })
}

/// V5120 at `node`'s `type` when it names a type whose plugin a run cannot use and the config
/// does not list: its block goes unchecked, and a run fails its calls (V5118).
fn unusable(project: &Project<'_>, node: &Node, listed: &[&str]) -> Option<Diagnostic> {
    let written = node.get("type")?;
    let (name, added) = project.plugin_types.get_key_value(written.as_str()?)?;
    let PluginTypeInput { plugin, state, .. } = added;
    if *state == TypeState::Ready || listed.contains(&plugin.as_str()) {
        return None;
    }
    let message = format!("a run cannot use plugin `{plugin}`, which adds type `{name}`: {}", state.reason());
    let diagnostic = Diagnostic::new(Code::V5120, written.span, message)
        .label("its block is not checked")
        .note("the run goes on; each call to an api of this type fails (V5118)");
    Some(diagnostic.help(format!("list it in `plugins:` in vibranium.config.yaml: `- id: {plugin}`")))
}

#[cfg(test)]
#[path = "plugin_types_tests.rs"]
pub(super) mod tests;
