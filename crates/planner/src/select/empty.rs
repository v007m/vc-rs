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
    PlanError::NothingSelected { reason, suggestion: near_tag(program, selection) }
}

/// The tag closest to a lone plain `--tag` that no test or test file has, ignoring case: `sample`
/// for `Sample` (D1632). None when the tag itself is there: the selection is empty for another
/// reason, and naming the tag back would be no help (D1644).
fn near_tag(program: &Program, selection: &Selection) -> Option<String> {
    let [wanted] = selection.tags.as_slice() else { return None };
    if wanted.contains([',', '&', '!', '*']) {
        return None;
    }
    let file_tags = program.test_files.values().flat_map(|file| &file.tags);
    let tags: Vec<&str> =
        file_tags.chain(program.tests.values().flat_map(|test| &test.tags)).map(|tag| tag.0.as_str()).collect();
    if tags.contains(&wanted.as_str()) {
        return None;
    }
    super::closest(wanted, tags.into_iter()).into_iter().next()
}

/// "no test has the tag `nope`", "no test matches the tags `a` and `b`" (each `--tag` in its own
/// backticks, so the "and" is not read as part of one), "no test matches `--grep zzz`", or these
/// joined by "and"; the bare selection when no flag filtered.
fn filtered(selection: &Selection) -> String {
    let mut parts = Vec::new();
    match selection.tags.as_slice() {
        [] => {}
        [tag] if tag.chars().all(|c| !",&!".contains(c)) => parts.push(format!("has the tag `{tag}`")),
        tags => {
            let each: Vec<String> = tags.iter().map(|tag| format!("`{tag}`")).collect();
            parts.push(format!("matches the tags {}", each.join(" and ")));
        }
    }
    if let Some(text) = &selection.grep {
        parts.push(format!("matches `--grep {text}`"));
    }
    if parts.is_empty() {
        parts.push("matches the selection".to_owned());
    }
    format!("no test {}", parts.join(" and "))
}
