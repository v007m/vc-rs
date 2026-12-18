//! V4028: a tag whose first word is a known namespace, but whose id that namespace does not
//! have (D1450). A user namespace (`acme-pii-email`) is never checked, and a tag that is not
//! kebab-case is V4004's.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{TagIds, TagNamespace, namespace_of};

use super::names::{TagSpot, tag_spots};
use super::{Lint, LintCx};
use crate::{naming, suggest};

/// V4028: a namespaced tag that names no id of its namespace.
pub struct NamespacedTags;

impl Lint for NamespacedTags {
    fn code(&self) -> Code {
        Code::V4028
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        tag_spots(cx).iter().filter_map(unknown_id).collect()
    }
}

fn unknown_id(spot: &TagSpot<'_>) -> Option<Diagnostic> {
    let tag = spot.text;
    let (namespace, id) = namespace_of(tag).filter(|_| naming::is_tag(tag))?;
    if namespace.knows(id) {
        return None;
    }
    let message = format!("tag `{tag}`: the `{}` namespace has no id `{id}`", namespace.word);
    let diagnostic = Diagnostic::new(Code::V4028, spot.span, message).label(format!("not an id of {}", namespace.name));
    Some(match namespace.ids {
        TagIds::Listed(_) => listed(diagnostic, spot, namespace),
        TagIds::Pattern { describe, .. } => diagnostic.help(format!("`{}` ids are {describe}", namespace.word)),
    })
}

/// The help and fix of a listed namespace: the id that differs only in zero-padding
/// (`owasp-llm1` is `owasp-llm01`), else the close ids.
fn listed(diagnostic: Diagnostic, spot: &TagSpot<'_>, namespace: &TagNamespace) -> Diagnostic {
    let TagIds::Listed(ids) = namespace.ids else { return diagnostic };
    let id = spot.text.get(namespace.word.len() + 1..).unwrap_or_default();
    let known: Vec<String> = ids.iter().map(|(id, _)| format!("{}-{id}", namespace.word)).collect();
    let Some(padded) = ids.iter().position(|(known, _)| unpadded(known) == unpadded(id)) else {
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        return suggest::hint(diagnostic, &suggest::Misspelling { word: spot.text, span: spot.span, known: &known });
    };
    let better = known.get(padded).cloned().unwrap_or_default();
    let diagnostic = diagnostic.help(format!("did you mean `{better}`?"));
    if !spot.exact {
        return diagnostic;
    }
    let edit = TextEdit::replace(spot.span, better.clone());
    diagnostic.fix(Fix::suggested(format!("Write `{better}`"), vec![edit]))
}

/// `id` with the leading zeros of each run of digits dropped: `llm01` and `llm1` are both `llm1`.
fn unpadded(id: &str) -> String {
    let mut out = String::new();
    let mut leading = true;
    for c in id.chars() {
        if c.is_ascii_digit() && c == '0' && leading {
            continue;
        }
        leading = !c.is_ascii_digit();
        out.push(c);
    }
    out
}
