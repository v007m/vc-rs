//! `source.openapi` paths (V2004): the spec file an api file syncs from must be in the project.
//! The path is relative to the api file, and `/` starts at the project root (D875); a URL, or a
//! path holding a template, is not checked. A bare path that names no file beside the api file
//! but one at the project root is V1019 with the rooted spelling as its fix (D936).

use std::collections::BTreeSet;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{FileKind, SourceFiles, SourcePath};
use vc_parser::Node;

use super::assets::{self, Known};
use super::project::{Project, Source};

/// Checks the `source.openapi` path of every api file against the definition files and `assets`.
pub fn check(project: &Project<'_>, files: &SourceFiles, assets: &BTreeSet<SourcePath>) -> Diagnostics {
    let mut known = Known { paths: assets::paths(files, assets), folder: Vec::new(), what: "`source.openapi` paths" };
    let apis = project.sources.iter().filter(|source| source.kind == FileKind::Api);
    let specs = apis.filter_map(|source| Some((source, source.root.get("source")?.get("openapi")?)));
    let mut found = Diagnostics::new();
    for (source, node) in specs {
        known.folder = assets::folder(source.path);
        found.extend(missing(source, node, &known));
    }
    found
}

/// V2004 when the spec at `node`, a path rather than a URL, names no file in the project.
fn missing(source: &Source<'_>, node: &Node, known: &Known<'_>) -> Option<Diagnostic> {
    let written = node.as_str().filter(|text| !text.contains("${") && !text.contains("://"))?;
    let target = assets::resolve(&assets::folder(source.path), written);
    if target.as_deref().is_some_and(|target| known.paths.contains(target)) {
        return None;
    }
    if let Some(old) = at_root((source, node, written), known) {
        return Some(old);
    }
    let label = target.map_or_else(|| "leads out of the project".to_owned(), |target| format!("no file at {target}"));
    let message = format!("`source.openapi` names {written}, which is not in the project");
    let diagnostic =
        Diagnostic::new(Code::V2004, node.span, message).label(label).note("`vc sync` reads the spec from it");
    Some(assets::hint(diagnostic, (source, node, written), known))
}

/// V1019 when a bare `written` names no file beside the api file but does name one at the project
/// root, where D875's first reading looked; the fix writes it from the root.
fn at_root((source, node, written): (&Source<'_>, &Node, &str), known: &Known<'_>) -> Option<Diagnostic> {
    if written.starts_with('/') || written.starts_with("..") {
        return None;
    }
    let path = assets::resolve(&[], written).filter(|path| known.paths.contains(path.as_str()))?;
    let range = assets::path_range(source, node, written)?;
    let message = format!("`source.openapi` names {written}, which is at the project root, not beside this file");
    let help = "a bare path is read from the api file's folder; a path from the project root starts with `/` (D875)";
    let edit = TextEdit { file: source.file, range, new_text: format!("/{path}") };
    let fix = Fix::certain(format!("Write /{path}"), vec![edit]);
    Some(Diagnostic::new(Code::V1019, node.span, message).label("old spelling").help(help).fix(fix))
}

#[cfg(test)]
#[path = "spec_files_tests.rs"]
mod tests;
