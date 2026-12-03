//! `$file` paths (V2004): each names a file in the project, relative to the file holding it.
//! A path holding a template is only known at run time, and a `#/pointer` after the path
//! points inside the file, so neither is checked here.

use std::collections::BTreeSet;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, TextEdit};
pub use vc_model::resolve_path as resolve;
use vc_model::{SourceFileId, SourceFiles, SourcePath};
use vc_parser::{Node, Value};

use super::project::{Project, Source};
use crate::suggest;

/// At most this many paths in a "did you mean one of" help.
const MAX_SUGGESTIONS: usize = 3;

/// The project's files, and the folder of the file being checked.
pub struct Known<'k> {
    pub paths: BTreeSet<&'k str>,
    pub folder: Vec<&'k str>,
    /// What the paths are, for the help: "`$file` paths".
    pub what: &'static str,
}

/// Checks every `$file` path against the definition files and `assets`.
pub fn check(project: &Project<'_>, files: &SourceFiles, assets: &BTreeSet<SourcePath>) -> Diagnostics {
    let mut known = Known { paths: paths(files, assets), folder: Vec::new(), what: "`$file` paths" };
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        let Some(file) = files.get(source.file) else { continue };
        known.folder = folder(file.path.as_str());
        let mut found = Vec::new();
        file_refs(source.root, &mut found);
        diagnostics.extend(found.into_iter().filter_map(|node| missing(source, node, &known)));
    }
    diagnostics
}

/// Every path in the project: the assets listed and the files given.
pub fn paths<'k>(files: &'k SourceFiles, assets: &'k BTreeSet<SourcePath>) -> BTreeSet<&'k str> {
    let mut paths: BTreeSet<&str> = assets.iter().map(SourcePath::as_str).collect();
    let numbered = (0..).map(SourceFileId::new).map_while(|id| files.get(id));
    paths.extend(numbered.map(|file| file.path.as_str()));
    paths
}

/// The folders `path` is in, outermost first.
pub fn folder(path: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    parts
}

/// Every `$file` value under `node`: the value of a map whose only key is `$file`.
fn file_refs<'n>(node: &'n Node, found: &mut Vec<&'n Node>) {
    match &node.value {
        Value::Map(entries) => match entries.as_slice() {
            [only] if only.key == vc_model::FILE_KEY => found.push(&only.value),
            _ => entries.iter().for_each(|entry| file_refs(&entry.value, found)),
        },
        Value::Seq(items) => items.iter().for_each(|item| file_refs(item, found)),
        Value::Scalar(_) => {}
    }
}

/// `path` as written from `folder`: `../data/user.json`.
fn relative(folder: &[&str], path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let shared = folder.iter().zip(&parts).take_while(|(a, b)| a == b).count();
    let mut written: Vec<&str> = vec![".."; folder.len() - shared];
    written.extend(&parts[shared..]);
    written.join("/")
}

/// V2004 when the `$file` at `node` names no file in the project.
fn missing(source: &Source<'_>, node: &Node, known: &Known<'_>) -> Option<Diagnostic> {
    let text = node.as_str().filter(|text| !text.contains("${"))?;
    let written = text.split('#').next().unwrap_or_default();
    let target = resolve(&known.folder, written);
    if target.as_deref().is_some_and(|target| known.paths.contains(target)) {
        return None;
    }
    let label = target.map_or_else(|| "leads out of the project".to_owned(), |target| format!("no file at {target}"));
    let message = format!("`$file` names {written}, which is not in the project");
    let diagnostic = Diagnostic::new(Code::V2004, node.span, message).label(label);
    Some(hint(diagnostic, (source, node, written), known))
}

/// The close paths as help, with a suggested fix when exactly one is close (certain only for a case-only difference, D952).
pub fn hint(
    diagnostic: Diagnostic,
    (source, node, written): (&Source<'_>, &Node, &str),
    known: &Known<'_>,
) -> Diagnostic {
    let rooted = written.starts_with('/');
    let candidates: Vec<String> = known
        .paths
        .iter()
        .map(|path| if rooted { format!("/{path}") } else { relative(&known.folder, path) })
        .collect();
    let mut close = suggest::close(written, candidates.iter().map(String::as_str));
    close.truncate(MAX_SUGGESTIONS);
    match close.as_slice() {
        [] if known.folder.is_empty() || rooted => {
            diagnostic.help(format!("{} are relative to the project root", known.what))
        }
        [] => {
            let place = known.folder.join("/");
            diagnostic.help(format!("{} are relative to the file that holds them, here {place}", known.what))
        }
        [one] => {
            let diagnostic = diagnostic.help(format!("did you mean `{one}`?"));
            match path_range(source, node, written) {
                Some(range) => {
                    let edit = TextEdit { file: source.file, range, new_text: (*one).to_owned() };
                    let certain = one.eq_ignore_ascii_case(written);
                    diagnostic.fix(suggest::fix(format!("Replace with {one}"), vec![edit], certain))
                }
                None => diagnostic,
            }
        }
        several => diagnostic.help(format!("did you mean one of {}?", suggest::quoted(several))),
    }
}

/// The bytes of the path in the file, when the scalar is written plain or quoted without escapes.
pub(super) fn path_range(source: &Source<'_>, node: &Node, written: &str) -> Option<std::ops::Range<usize>> {
    let start = node.span.start.offset;
    let quoted = matches!(source.text.get(start..=start), Some("'" | "\""));
    source.word_at(start + usize::from(quoted), written)
}

#[cfg(test)]
mod tests {
    use super::{folder, relative, resolve};

    #[test]
    fn paths_resolve_from_the_folder_and_stay_in_the_project() {
        let here = folder("services/users/crud.test.yaml");
        assert_eq!(here, ["services", "users"]);
        assert_eq!(resolve(&here, "data/u.json").as_deref(), Some("services/users/data/u.json"));
        assert_eq!(resolve(&here, "./../../openapi//u.yaml").as_deref(), Some("openapi/u.yaml"));
        assert_eq!(resolve(&here, "../../../u.json"), None);
        assert_eq!(resolve(&folder("x.api.yaml"), "u.json").as_deref(), Some("u.json"));
    }

    #[test]
    fn a_leading_slash_starts_at_the_project_root() {
        let deep = folder("services/users/sub/crud.test.yaml");
        assert_eq!(resolve(&deep, "/schemas/user.json").as_deref(), Some("schemas/user.json"));
        assert_eq!(resolve(&deep, "/./a//b.json").as_deref(), Some("a/b.json"));
        assert_eq!(resolve(&deep, "/../u.json"), None);
        assert_eq!(resolve(&deep, "schemas/user.json").as_deref(), Some("services/users/sub/schemas/user.json"));
    }

    #[test]
    fn paths_are_written_back_from_the_folder() {
        let here = ["services", "users"];
        assert_eq!(relative(&here, "services/users/data/u.json"), "data/u.json");
        assert_eq!(relative(&here, "openapi/u.yaml"), "../../openapi/u.yaml");
        assert_eq!(relative(&here, "services/orders/o.json"), "../orders/o.json");
        assert_eq!(relative(&[], "a/b.json"), "a/b.json");
    }
}
