//! What a summary key needs beside it (D1306–D1313): `gap` and `groupBaseline` need `groupBy`;
//! `tpr`, `tnr` and `kappa` need `labels`; `diff` needs `summary.baseline`; and the keys that read
//! example columns (`groupBy`, `labels`, `cluster`, `baseline`, `diff`) need `examples`. A
//! missing key is V2211, a column the rows lack V2103. A metric no call of the test can give a
//! value is V2213, as for load thresholds (D1190).

use vc_diagnostics::{Code, Diagnostic};
use vc_parser::{Entry, Node};

use super::ai_load::{self, Reached};
use super::columns::Columns;
use super::project::{self, Project};
use super::summary::Cx;
use crate::suggest;

/// A key, and the sibling it needs.
struct Need {
    key: &'static str,
    needs: &'static str,
}

/// The keys of an entry that need a sibling key.
const ENTRY_NEEDS: [Need; 6] = [
    Need { key: "gap", needs: "groupBy" },
    Need { key: "worstGroup", needs: "groupBy" },
    Need { key: "groupBaseline", needs: "groupBy" },
    Need { key: "tpr", needs: "labels" },
    Need { key: "tnr", needs: "labels" },
    Need { key: "kappa", needs: "labels" },
];

/// The keys of an entry that read example rows.
const ENTRY_ROWS: [&str; 3] = ["groupBy", "labels", "diff"];

/// The summary's own keys that read example rows.
const SUMMARY_ROWS: [&str; 2] = ["cluster", "baseline"];

/// How `groupBy` names a tag namespace instead of a column.
const TAG_GROUPS: &str = "tag:";

/// The keys that name an example column.
const COLUMN_KEYS: [&str; 3] = ["groupBy", "labels", "cluster"];

/// The problems of what `node`, one entry, needs.
pub fn entry(cx: &Cx<'_, '_>, node: &Node) -> Vec<Diagnostic> {
    let siblings = ENTRY_NEEDS.iter().filter(|need| node.get(need.needs).is_none());
    let mut found: Vec<Diagnostic> =
        siblings.filter_map(|need| node.entry(need.key).map(|entry| missing(entry, need.needs))).collect();
    if let Some(diff) = node.entry("diff").filter(|_| cx.summary.get("baseline").is_none()) {
        found.push(missing(diff, "summary.baseline"));
    }
    found.extend(rows_and_columns(cx, node, &ENTRY_ROWS));
    found
}

/// The problems of what the summary's own keys need.
pub fn summary(cx: &Cx<'_, '_>) -> Vec<Diagnostic> {
    rows_and_columns(cx, cx.summary, &SUMMARY_ROWS)
}

/// V2211 at each of `keys` in `node` on a test without `examples`; V2103 at a column its rows lack.
fn rows_and_columns(cx: &Cx<'_, '_>, node: &Node, keys: &[&str]) -> Vec<Diagnostic> {
    let written = keys.iter().filter_map(|key| node.entry(key));
    let Some(columns) = &cx.columns else { return written.map(|entry| missing(entry, "examples")).collect() };
    let Columns::Known(known) = columns else { return Vec::new() };
    let named = written.filter(|entry| COLUMN_KEYS.contains(&entry.key.as_str()));
    let check = |entry: &Entry| {
        tag_namespace(entry).map_or_else(|| unknown_column(entry, known), |namespace| tag_groups(entry, namespace))
    };
    named.filter_map(check).collect()
}

/// The namespace of `groupBy: tag:<ns>`, which groups rows by their tags in it (D1453), not by
/// a column.
fn tag_namespace(entry: &Entry) -> Option<&str> {
    entry.value.as_str()?.strip_prefix(TAG_GROUPS).filter(|_| entry.key == "groupBy")
}

/// V2222 when the `<ns>` of `groupBy: tag:<ns>` is not lower kebab-case words.
fn tag_groups(entry: &Entry, namespace: &str) -> Option<Diagnostic> {
    if crate::naming::is_tag(namespace) {
        return None;
    }
    let message = format!("`groupBy: {TAG_GROUPS}{namespace}` names no tag namespace");
    let diagnostic = Diagnostic::new(Code::V2222, entry.value.span, message).label("not a namespace");
    Some(diagnostic.help("write the namespace's leading tag words in lower kebab-case: `tag:owasp`, `tag:acme-pii`"))
}

fn missing(entry: &Entry, needs: &str) -> Diagnostic {
    let message = format!("`{}` needs `{needs}`", entry.key);
    let diagnostic = Diagnostic::new(Code::V2211, entry.key_span, message).label(format!("no `{needs}` here"));
    diagnostic.help(format!("add `{needs}`, or remove `{}`", entry.key))
}

fn unknown_column(entry: &Entry, known: &[String]) -> Option<Diagnostic> {
    let column = entry.value.as_str()?;
    if known.iter().any(|name| name == column) {
        return None;
    }
    let message = format!("`{}: {column}` names no column of this test's examples", entry.key);
    let diagnostic = Diagnostic::new(Code::V2103, entry.value.span, message).label(format!("no row has `{column}`"));
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    let diagnostic = diagnostic.help(format!("the columns are {}", suggest::quoted(&known)));
    Some(suggest::hint(diagnostic, &suggest::Misspelling { word: column, span: entry.value.span, known: &known }))
}

/// V2213 at each metric no call of the test can give a value.
pub fn metrics(project: &Project<'_>, cx: &Cx<'_, '_>) -> Vec<Diagnostic> {
    let Some(id) = project::text(cx.test, "id") else { return Vec::new() };
    let reached = ai_load::reached(project, &cx.source.full(id));
    let metrics = cx.summary.entries().iter().filter_map(|entry| Some((entry, ai_load::needs(&entry.key)?)));
    metrics
        .filter(|(_, timed)| !reached.unknown && !gives(reached, *timed))
        .map(|(entry, timed)| unreachable(entry, timed))
        .collect()
}

const fn gives(reached: Reached, timed: bool) -> bool {
    if timed { reached.timed } else { reached.ai }
}

fn unreachable(entry: &Entry, timed: bool) -> Diagnostic {
    let api = if timed { "`sse` api with an `ai` block" } else { "api with an `ai` block" };
    let message = format!("`{}` has no value here: the test calls no {api}", entry.key);
    let diagnostic = Diagnostic::new(Code::V2213, entry.key_span, message).label("no call gives it a value");
    diagnostic.help(format!("call an {api}, or remove `{}`", entry.key))
}
