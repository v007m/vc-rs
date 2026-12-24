//! A check of a finished test as the Run tab shows it: whether it held, its key and line, why it
//! failed, and a score's value and critique.

use serde_json::Value;
use vc_engine::{CheckResult, Names, Score};

use crate::excerpt::SpanAt;
use crate::theme::clean;

/// One check of a finished test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLine {
    /// Whether it held.
    pub passed: bool,
    /// Its `expect` key: `status`, `body.match.items[*].price`.
    pub label: String,
    /// The line it is written on, when the program has its file.
    pub line: Option<u32>,
    /// Where it is written, when the program has its file, for its excerpt (D1566).
    pub at: Option<SpanAt>,
    /// A failed check's unified diff of the expected and actual JSON, when both are objects or
    /// lists.
    pub diff: Option<String>,
    /// Why it failed: the expected and actual values, or the error it hit.
    pub detail: Option<String>,
    /// A `scores` check's value: `0.82`, `0.82 measured` for an entry that does not gate,
    /// `unknown` or `error` (D1208, D1247), with ` cached` after a verdict read from the verdict
    /// cache (D1289).
    pub score: Option<String>,
    /// Whether its score is `unknown`, which is marked `?` in the warning colour.
    pub unknown: bool,
    /// A model or plugin score's reason, which holds the judge's critique, when the check held (a
    /// failed check's `detail` has it): masked by the run, and cut to [`CRITIQUE_CHARS`] (D1249);
    /// then a plugin score's plugin, categories and own verdict (D1412).
    pub critique: Option<String>,
}

/// The most characters of a judge's critique the detail shows (D1249).
pub const CRITIQUE_CHARS: usize = 1000;

/// A check as the Run tab shows it.
pub fn check_line(names: &Names, check: &CheckResult) -> CheckLine {
    let span = check.span;
    let at = names.location(span).map(|at| SpanAt {
        path: at.path,
        start: (at.line, at.column),
        end: (span.end.line, span.end.column),
    });
    let detail = (!check.passed).then(|| clean(&vc_engine::check_detail(check)));
    let score = check.score.as_ref();
    CheckLine {
        passed: check.passed,
        label: clean(&vc_engine::check_label(check)),
        line: at.as_ref().map(|at| at.start.0),
        at,
        diff: check.diff.clone().filter(|_| !check.passed),
        detail,
        score: score.map(score_text),
        unknown: score.is_some_and(Score::is_unknown),
        critique: score.and_then(|score| critique(check.passed, score)),
    }
}

/// A held model or plugin score's reason (a failed check's `detail` has it), then a plugin
/// score's plugin, categories and own verdict (D1412).
fn critique(passed: bool, score: &Score) -> Option<String> {
    let said = (passed && (score.by_model() || score.by_plugin())).then(|| cut(&clean(&score.reason)));
    let parts: Vec<String> = said.into_iter().chain(plugin_detail(&score.raw)).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// `plugin toxicity@0.1.0 · insult, toxicity · said fail`, from a plugin score's `raw.plugin`.
fn plugin_detail(raw: &Value) -> Option<String> {
    let block = raw.get("plugin")?;
    let text = |key: &str| block.get(key).and_then(Value::as_str);
    let version = text("version").map(|version| format!("@{version}")).unwrap_or_default();
    let mut parts = vec![format!("plugin {}{version}", text("id")?)];
    let categories = block.get("categories").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let words: Vec<&str> = categories.iter().filter_map(Value::as_str).collect();
    parts.extend((!words.is_empty()).then(|| words.join(", ")));
    parts.extend(text("verdict").map(|verdict| format!("said {verdict}")));
    Some(clean(&parts.join(" · ")))
}

/// `0.82`, `0.82 measured`, `unknown`, `error`, then ` cached` for a verdict from the cache.
fn score_text(score: &Score) -> String {
    let value = Score::shown(score.value.as_ref(), score.verdict);
    let value = if score.gates { value } else { format!("{value} measured") };
    if Score::cached(&score.raw) { format!("{value} cached") } else { value }
}

/// `text` cut to [`CRITIQUE_CHARS`] characters, with `…` when cut.
fn cut(text: &str) -> String {
    match text.char_indices().nth(CRITIQUE_CHARS) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "check_line_tests.rs"]
mod tests;
