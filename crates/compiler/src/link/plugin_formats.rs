//! An `ai.format` that is a lowercase word but no built-in format names a format a plugin adds
//! (D1431), so the shape check lets it through. Here, a format no plugin adds is V2302, with the
//! close built-in or added format as its fix, else the `vc plugin add` help; and a format whose
//! plugin a run cannot use, and that the config's `plugins:` does not list (the engine warns
//! about one it does), is V5120. `ai_keys` holds a plugin format to whole bodies (V2213).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiFormatName, FileKind};
use vc_parser::Node;

use super::plugin_types;
use super::project::{self, Project};
use crate::{PluginFormatInput, TypeState, shape_check};

/// What V2302 says a format no plugin adds needs.
const ADD_HELP: &str = "a plugin format needs `vc plugin add <source>`";

/// Every `ai` block's `format`, a file's and each api's.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let listed = plugin_types::listed(project);
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Api) {
        let apis = project::list(source.root, "apis").iter();
        for written in std::iter::once(source.root).chain(apis).filter_map(|node| node.get("ai")?.get("format")) {
            diagnostics.extend(problem(project, written, &listed));
        }
    }
    diagnostics
}

/// The problem of the `format` `written`, when it is a lowercase word no built-in is.
fn problem(project: &Project<'_>, written: &Node, listed: &[&str]) -> Option<Diagnostic> {
    let name = written.as_str().filter(|name| plugged(name))?;
    let Some(added) = project.plugin_formats.get(name) else { return Some(unknown(project, written, name)) };
    unusable(written, (name, added), listed)
}

/// Whether `name` is written as a format a plugin adds: a lowercase word no built-in is.
fn plugged(name: &str) -> bool {
    AiFormatName::from_key(name).is_none() && crate::is_lower_word(name, true)
}

/// V2302 at `written`, a format neither built in nor added, with the close one as its fix.
fn unknown(project: &Project<'_>, written: &Node, name: &str) -> Diagnostic {
    let mut words: Vec<&str> = AiFormatName::ALL.iter().map(|format| format.key()).collect();
    words.extend(project.plugin_formats.keys().map(String::as_str));
    let diagnostic = shape_check::unknown_word(written, name, &words);
    if diagnostic.fixes.is_empty() { diagnostic.help(ADD_HELP) } else { diagnostic }
}

/// V5120 at `written` when a run cannot use the format's plugin and the config does not list it:
/// a run fails each call that reads with it (V5118).
fn unusable(written: &Node, (name, added): (&str, &PluginFormatInput), listed: &[&str]) -> Option<Diagnostic> {
    let PluginFormatInput { plugin, state } = added;
    if *state == TypeState::Ready || listed.contains(&plugin.as_str()) {
        return None;
    }
    let message = format!("a run cannot use plugin `{plugin}`, which adds format `{name}`: {}", state.reason());
    let diagnostic = Diagnostic::new(Code::V5120, written.span, message)
        .label("its answers cannot be read")
        .note("the run goes on; each call fails (V5118)");
    Some(diagnostic.help(format!("list it in `plugins:` in vibranium.config.yaml: `- id: {plugin}`")))
}

#[cfg(test)]
#[path = "plugin_formats_tests.rs"]
mod tests;
