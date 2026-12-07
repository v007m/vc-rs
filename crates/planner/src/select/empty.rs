//! Why a selection picked no test (D960).

use vc_model::Program;

use crate::{PlanError, Selection};

/// The refusal for a selection that picked nothing, naming the flags that filtered; when
/// `--changed` alone touched no test (`touched` is false), that is not a failure (D972).
pub fn nothing_selected(program: &Program, selection: &Selection, touched: bool) -> PlanError {
    if selection.changed.is_some() && !touched {
        return PlanError::NothingChanged;
    }
    let reason = if program.tests.is_empty() { "the project has no tests".to_owned() } else { filtered(selection) };
    PlanError::NothingSelected { reason }
}

/// "no test has the tag `nope`", "no test matches `--grep zzz`", or both joined by "and"; the
/// bare selection when no flag filtered.
fn filtered(selection: &Selection) -> String {
    let mut parts = Vec::new();
    match selection.tags.as_slice() {
        [] => {}
        [tag] if tag.chars().all(|c| !",&!".contains(c)) => parts.push(format!("has the tag `{tag}`")),
        tags => parts.push(format!("matches the tags `{}`", tags.join(" and "))),
    }
    if let Some(text) = &selection.grep {
        parts.push(format!("matches `--grep {text}`"));
    }
    if parts.is_empty() {
        parts.push("matches the selection".to_owned());
    }
    format!("no test {}", parts.join(" and "))
}
