//! V3105: an `allowFailure` on a test file or a test that gives no reason: `true`, or a blank one (D865).

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_parser::{Node, ScalarKind};

use super::{Lint, LintCx};
use crate::link;
use crate::link::Source;

/// What the help suggests as a reason: no ` #`, which YAML would read as a comment.
const EXAMPLE: &str = "`allowFailure: known bug, see issue 123`";

/// The placeholder the suggested fix writes in place of `true`.
const PLACEHOLDER: &str = "TODO say why a failure is allowed";

/// Reports every `allowFailure` that is `true` or has a blank reason.
pub struct AllowReasons;

impl Lint for AllowReasons {
    fn code(&self) -> Code {
        Code::V3105
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for source in cx.test_files() {
            let allowed = std::iter::once(source.root).chain(link::list(source.root, "tests"));
            found.extend(
                allowed.filter_map(|node| node.get("allowFailure")).filter_map(|node| self.blank(source, node)),
            );
        }
        found
    }
}

impl AllowReasons {
    fn blank(&self, source: &Source<'_>, allow: &Node) -> Option<Diagnostic> {
        let reason = allow.get("reason").unwrap_or(allow);
        let scalar = reason.as_scalar();
        let text = scalar.map_or("", |scalar| scalar.text.as_str());
        let boolean = scalar.is_some_and(|scalar| scalar.kind == ScalarKind::Bool);
        if boolean && text.eq_ignore_ascii_case("false") || !boolean && !text.trim().is_empty() {
            return None;
        }
        let diagnostic = Diagnostic::new(self.code(), reason.span, "`allowFailure` needs a reason");
        if !boolean {
            return Some(diagnostic.label("no reason given").help(format!("say why, for the report: {EXAMPLE}")));
        }
        let help = format!("`allowFailure` takes the reason itself, not `{text}`: {EXAMPLE}");
        Some(diagnostic.label(format!("`{text}` is not a reason")).help(help).fix(placeholder_fix(
            source,
            reason,
            PLACEHOLDER,
        )))
    }
}

/// The suggested fix of a boolean in place of a reason, for `allowFailure` and `skip` alike.
pub(super) fn placeholder_fix(source: &Source<'_>, reason: &Node, placeholder: &str) -> Fix {
    let edit = TextEdit { file: source.file, range: reason.span.byte_range(), new_text: placeholder.to_owned() };
    Fix::suggested("Write a reason in place of `true`", vec![edit])
}
