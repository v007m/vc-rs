//! V4016: a `body.match` path written as `JSONPath`, `$.data.id`. A leading `$` is the body
//! itself, so the path works (D860), but the docs write it without: `data.id`.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_parser::{Entry, Node};

use super::{Lint, LintCx};
use crate::link;
use crate::link::Source;

/// Reports every `body.match` path that starts with `$.` or `$[`.
pub struct JsonPaths;

impl Lint for JsonPaths {
    fn code(&self) -> Code {
        Code::V4016
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for source in &cx.project.sources {
            let paths = holders(source).into_iter().flat_map(matched);
            found.extend(paths.filter_map(|entry| self.rooted(source, entry)));
        }
        found
    }
}

impl JsonPaths {
    fn rooted(&self, source: &Source<'_>, entry: &Entry) -> Option<Diagnostic> {
        let path = link::root_free(&entry.key);
        if path.is_empty() || path.len() + 1 != entry.key.len() {
            return None;
        }
        let message = format!("`{}` starts with `$`, the body's root", entry.key);
        let diagnostic = Diagnostic::new(self.code(), entry.key_span, message)
            .label("write it without the `$`")
            .help(format!("a path is written from the body's root: `{}`", path.strip_prefix('.').unwrap_or(path)));
        let edit = TextEdit::replace(entry.key_span, written(source, entry, path));
        Some(diagnostic.fix(Fix::certain(format!("Write `{}`", path.strip_prefix('.').unwrap_or(path)), vec![edit])))
    }
}

/// The key as written without its `$`, in the quotes it had; a path that starts with `[` needs them.
fn written(source: &Source<'_>, entry: &Entry, path: &str) -> String {
    let path = path.strip_prefix('.').unwrap_or(path);
    let quote = source.text.get(entry.key_span.byte_range()).and_then(|key| key.chars().next());
    match quote.filter(|mark| matches!(mark, '"' | '\'')) {
        Some(mark) => format!("{mark}{path}{mark}"),
        None if path.starts_with('[') => format!("\"{path}\""),
        None => path.to_owned(),
    }
}

/// The maps of `source` that hold an `expect`: apis, tests and actions, and a `poll`'s `until`.
fn holders<'n>(source: &Source<'n>) -> Vec<&'n Node> {
    let root = source.root;
    let mut found: Vec<&Node> = link::list(root, "apis").iter().collect();
    found.extend(link::list(root, "tests"));
    found.extend(link::actions(source));
    let polls: Vec<&Node> = found.iter().filter_map(|holder| holder.get("poll")?.get("until")).collect();
    let mut checks: Vec<&Node> = found.iter().filter_map(|holder| holder.get("expect")).collect();
    checks.extend(polls);
    checks
}

/// The entries of `body.match` in an `expect` map.
fn matched(expect: &Node) -> &[Entry] {
    expect.get("body").and_then(|body| body.get("match")).map(Node::entries).unwrap_or_default()
}
