//! An api `type` that is a lowercase word but no built-in type names a type a plugin adds
//! (D1165), so the shape check lets it through with its block. Here, a type no plugin adds is
//! V2302, with the close built-in type as its fix.

use vc_diagnostics::Diagnostics;
use vc_model::FileKind;
use vc_parser::Node;

use super::project;
use super::project::Project;
use crate::shape_check;
use crate::shapes::PROTOCOLS;

/// Every api file's `type` and its apis' own, against the built-in types.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Api) {
        let apis = project::list(source.root, "apis");
        diagnostics.extend(std::iter::once(source.root).chain(apis).filter_map(unknown));
    }
    diagnostics
}

/// V2302 for `node`'s `type` when it is a word that names neither a built-in type nor one a
/// plugin adds; any other value is the shape check's.
fn unknown(node: &Node) -> Option<vc_diagnostics::Diagnostic> {
    let written = node.get("type")?;
    let text = written.as_str().filter(|text| crate::is_lower_word(text, false) && !PROTOCOLS.contains(text))?;
    Some(shape_check::unknown_word(written, text, PROTOCOLS))
}

#[cfg(test)]
#[path = "plugin_types_tests.rs"]
mod tests;
