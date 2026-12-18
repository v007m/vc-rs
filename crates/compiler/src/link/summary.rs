//! A test's `summary` (D1300–D1313), checked against the test it reduces. Every value is literal
//! (V2302). A `scores` label names an `expect.scores` label of the test's body (V2222, with the
//! closest label); `ci`, `k`, `distribution.reference` and `overall.passRate` must make sense for
//! the test (V2222); `passAll: 3` beside another `k` is V2214; what a key needs beside it is
//! V2211 or V2103 ([`summary_needs`](super::summary_needs)); a metric no call can give is V2213;
//! and a reducer that needs repeated samples on a test that takes one is V4026.

use vc_diagnostics::{Code, Diagnostic, Diagnostics, TextEdit};
use vc_model::{CiLevel, FileKind, Reducer};
use vc_parser::{Entry, Node, Value};

use super::columns::{self, Columns};
use super::data::Data;
use super::project::{self, Project, Source};
use super::summary_labels::{self, Label};
use super::summary_needs;
use crate::suggest::{self, Misspelling};

/// The keys `overall` takes (D1311).
const OVERALL: [&str; 5] = ["mean", "passRate", "ci", "diff", "excluded"];

/// The reducers that compare k samples of one row.
const PASS_K: [Reducer; 2] = [Reducer::PassAny, Reducer::PassAll];

/// The keys that set the k of pass@k and pass^k.
const K_KEYS: [&str; 3] = ["k", "passAny", "passAll"];

/// What the checks of one test's summary know about the test.
pub struct Cx<'c, 'a> {
    pub source: &'c Source<'a>,
    pub test: &'a Node,
    pub summary: &'a Node,
    /// The score labels of the test's body.
    pub labels: Vec<Label>,
    /// The columns of its examples; `None` without `examples`.
    pub columns: Option<Columns>,
    /// Its literal `repeat`, 1 when not written.
    pub repeat: i64,
}

pub fn check(project: &Project<'_>, data: &Data<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Test) {
        for test in project::list(source.root, "tests") {
            let Some(summary) = test.get("summary") else { continue };
            let labels = summary_labels::of(project, source, test);
            let columns = columns::known(source, test, data);
            let repeat = test.get("repeat").and_then(whole).unwrap_or(1);
            let cx = Cx { source, test, summary, labels, columns, repeat };
            diagnostics.extend(cx.problems(project));
        }
    }
    diagnostics
}

impl Cx<'_, '_> {
    fn problems(&self, project: &Project<'_>) -> Vec<Diagnostic> {
        let mut found = templated(self.summary);
        let entries = self.summary.get("scores").map(Node::entries).unwrap_or_default();
        for entry in entries {
            found.extend(self.unknown_label(entry));
            found.extend(self.entry(&entry.value));
        }
        if let Some(overall) = self.summary.entry("overall") {
            found.extend(self.overall(overall));
            found.extend(self.entry(&overall.value));
        }
        found.extend(summary_needs::summary(self));
        found.extend(summary_needs::metrics(project, self));
        found
    }

    /// V2222 at a `scores` label that is no score of the test's body.
    fn unknown_label(&self, entry: &Entry) -> Option<Diagnostic> {
        if self.labels.iter().any(|label| label.name == entry.key) {
            return None;
        }
        let known: Vec<&str> = self.labels.iter().map(|label| label.name.as_str()).collect();
        let message = format!("`{}` is no `expect.scores` label of this test", entry.key);
        let diagnostic = Diagnostic::new(Code::V2222, entry.key_span, message).label("no score has this label");
        let help = if known.is_empty() {
            "a summary reduces the test's scores; add an `expect.scores` entry first".to_owned()
        } else {
            format!("the test's score labels are {}", suggest::quoted(&known))
        };
        Some(suggest::hint(
            diagnostic.help(help),
            &Misspelling { word: &entry.key, span: entry.key_span, known: &known },
        ))
    }

    /// The problems of one entry, under `scores` or `overall`.
    fn entry(&self, node: &Node) -> Vec<Diagnostic> {
        let mut found: Vec<Diagnostic> = node.entry("ci").and_then(ci).into_iter().collect();
        found.extend(self.k(node));
        found.extend(k_conflict(node));
        found.extend(self.interval_of_one(node));
        found.extend(node.get("distribution").and_then(|node| node.entry("reference")).and_then(reference));
        found.extend(summary_needs::entry(self, node));
        found.extend(self.single_samples(node));
        found
    }

    /// V2213 at an `overall` key it does not take, and V2222 at `overall.passRate` when no entry gates.
    fn overall(&self, overall: &Entry) -> Vec<Diagnostic> {
        let stray = overall.value.entries().iter().filter(|entry| !OVERALL.contains(&entry.key.as_str()));
        let mut found: Vec<Diagnostic> = stray.map(not_overall).collect();
        let gating = self.labels.iter().any(|label| label.gates);
        if let Some(rate) = overall.value.entry("passRate").filter(|_| !gating) {
            let message = "`overall.passRate` counts an instance that passes every gating score, and no score gates";
            let diagnostic = Diagnostic::new(Code::V2222, rate.key_span, message).label("nothing to pass");
            found.push(diagnostic.help("give a score a `threshold`, or gate `overall.mean` instead"));
        }
        found
    }

    /// V2222 at a `k`, or a whole-number `passAny`/`passAll`, above the test's `repeat`.
    fn k(&self, node: &Node) -> Vec<Diagnostic> {
        let keys = K_KEYS.into_iter();
        let written = keys.filter_map(|key| node.entry(key)).filter_map(|entry| Some((entry, whole(&entry.value)?)));
        written.filter(|(_, k)| *k > self.repeat).map(|(entry, k)| self.above_repeat(entry, k)).collect()
    }

    fn above_repeat(&self, entry: &Entry, k: i64) -> Diagnostic {
        let message = format!("`{}: {k}` needs {k} samples per row, and the test takes {}", entry.key, self.repeat);
        let diagnostic = Diagnostic::new(Code::V2222, entry.value.span, message).label("more than `repeat`");
        let diagnostic = diagnostic.help(format!("set `repeat: {k}` on the test, or lower `{}`", entry.key));
        let Some(repeat) = self.test.get("repeat") else { return diagnostic };
        let edit = TextEdit { file: self.source.file, range: repeat.span.byte_range(), new_text: k.to_string() };
        diagnostic.fix(suggest::fix(format!("Set `repeat: {k}`"), vec![edit], false))
    }

    /// V2222 at `ci` beside a `passAny` or `passAll` gate on a test without `examples`.
    fn interval_of_one(&self, node: &Node) -> Option<Diagnostic> {
        let ci = node.entry("ci").filter(|_| self.columns.is_none())?;
        let gated = PASS_K.iter().any(|reducer| node.get(reducer.key()).is_some_and(is_map));
        let message = "`ci` on pass@k needs `examples`: without them the test is one row, which has no interval";
        gated.then(|| {
            Diagnostic::new(Code::V2222, ci.key_span, message).label("one row").help("add `examples`, or remove `ci`")
        })
    }

    /// V4026 at `passAny`/`passAll` on a test of one sample per row, and at `entropy` with one
    /// sample per unit.
    fn single_samples(&self, node: &Node) -> Vec<Diagnostic> {
        if self.repeat > 1 {
            return Vec::new();
        }
        let pass_k = PASS_K.iter().filter_map(|reducer| node.entry(reducer.key()));
        let entropy = node.entry("entropy").filter(|_| node.get("groupBy").is_none());
        pass_k.chain(entropy).map(single).collect()
    }
}

/// The whole number at `node`, as written.
fn whole(node: &Node) -> Option<i64> {
    node.as_scalar().and_then(|scalar| scalar.text.parse().ok())
}

const fn is_map(node: &Node) -> bool {
    matches!(node.value, Value::Map(_))
}

/// V2302 at each text under `node` that holds a `${…}`: every summary value is literal (D1301).
pub fn templated(node: &Node) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    walk(node, &mut found);
    found
}

fn walk(node: &Node, found: &mut Vec<Diagnostic>) {
    match &node.value {
        Value::Scalar(scalar) if scalar.text.contains("${") => {
            let message = "a summary value is literal, so `vc check` knows every gate; this one is a template";
            let diagnostic = Diagnostic::new(Code::V2302, node.span, message).label("a template");
            found.push(diagnostic.help("write the value itself, such as `0.9` or `500ms`"));
        }
        Value::Scalar(_) => {}
        Value::Seq(items) => items.iter().for_each(|item| walk(item, found)),
        Value::Map(entries) => entries.iter().for_each(|entry| walk(&entry.value, found)),
    }
}

/// V2222 at a `ci` that is not 80, 90, 95 or 99.
fn ci(entry: &Entry) -> Option<Diagnostic> {
    let level = whole(&entry.value).and_then(|n| u32::try_from(n).ok()).and_then(CiLevel::from_percent);
    let written = entry.value.as_scalar().map_or("", |scalar| scalar.text.as_str());
    let message = format!("`ci: {written}` is no level a summary reports");
    let diagnostic = Diagnostic::new(Code::V2222, entry.value.span, message).label("not 80, 90, 95 or 99");
    level.is_none().then(|| diagnostic.help("write `ci: 95`, or 80, 90 or 99"))
}

/// V2214 at a whole-number `passAny`, `passAll` or `k` whose k differs from the first one written.
fn k_conflict(node: &Node) -> Vec<Diagnostic> {
    let written = K_KEYS.into_iter();
    let ks: Vec<(&Entry, i64)> =
        written.filter_map(|key| node.entry(key)).filter_map(|e| Some((e, whole(&e.value)?))).collect();
    let Some(&(_, first)) = ks.first() else { return Vec::new() };
    ks.iter().filter(|(_, k)| *k != first).map(|(entry, _)| clash(entry)).collect()
}

fn clash(entry: &Entry) -> Diagnostic {
    let message = format!("`{}` sets a k other than its sibling's", entry.key);
    let diagnostic = Diagnostic::new(Code::V2214, entry.value.span, message).label("another k");
    diagnostic.help("one entry has one k: write `k` once, and `passAny` and `passAll` as matchers")
}

/// V2222 at a `distribution.reference` whose shares do not sum to 1.
fn reference(entry: &Entry) -> Option<Diagnostic> {
    let shares = entry.value.entries().iter().map(|share| share.value.as_scalar()?.text.parse::<f64>().ok());
    let total: f64 = shares.collect::<Option<Vec<f64>>>()?.iter().sum();
    let message = format!("the reference shares sum to {total}, not 1");
    let diagnostic = Diagnostic::new(Code::V2222, entry.value.span, message).label("not a distribution");
    ((total - 1.0).abs() > 1e-9).then(|| diagnostic.help("make the shares sum to 1, such as `{yes: 0.5, no: 0.5}`"))
}

fn not_overall(entry: &Entry) -> Diagnostic {
    let message = format!("`{}` does not apply to `overall`", entry.key);
    let diagnostic = Diagnostic::new(Code::V2213, entry.key_span, message).label("not an `overall` key");
    diagnostic.help(format!(
        "`overall` takes {}; move `{}` under `scores.<label>`",
        suggest::quoted(&OVERALL),
        entry.key
    ))
}

fn single(entry: &Entry) -> Diagnostic {
    let message = format!("`{}` needs repeated samples, and the test takes one per row", entry.key);
    let diagnostic = Diagnostic::new(Code::V4026, entry.key_span, message).label("one sample per row");
    diagnostic.help("set `repeat: 5` or more on the test")
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
