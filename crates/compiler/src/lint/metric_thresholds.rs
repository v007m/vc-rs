//! Load thresholds that cannot work (D959): a threshold is an ordering matcher (V2306), and the
//! rate metrics `rps`, `iterations` and `outputTokens` count per second and `cost` is in USD, so
//! they take a plain number (V2301).

use vc_diagnostics::{Code, Diagnostic};
use vc_model::FileKind;
use vc_parser::{Entry, Node, Value};

use super::{Lint, LintCx};
use crate::link;

/// The matchers a threshold may use.
const ORDERING: [&str; 4] = ["$lt", "$lte", "$gt", "$gte"];

/// A metric a threshold may name: its example threshold, and what it measures when it takes a
/// number without a unit.
pub(super) struct Metric {
    pub name: &'static str,
    pub example: &'static str,
    pub plain: Option<&'static str>,
}

const fn metric(name: &'static str, example: &'static str, plain: Option<&'static str>) -> Metric {
    Metric { name, example, plain }
}

/// The count per second a rate metric measures.
const RATE: Option<&str> = Some("a count per second");

/// Every metric a threshold may name.
pub(super) const METRICS: [Metric; 14] = [
    metric("p50", "{$lt: 200ms}", None),
    metric("p90", "{$lt: 200ms}", None),
    metric("p95", "{$lt: 200ms}", None),
    metric("p99", "{$lt: 200ms}", None),
    metric("max", "{$lt: 200ms}", None),
    metric("errorRate", "{$lt: 1%}", None),
    metric("rps", "{$gte: 10}", RATE),
    metric("iterations", "{$gte: 10}", RATE),
    metric("firstTokenP50", "{$lt: 500ms}", None),
    metric("firstTokenP95", "{$lt: 500ms}", None),
    metric("firstTokenP99", "{$lt: 500ms}", None),
    metric("perTokenP95", "{$lt: 50ms}", None),
    metric("outputTokens", "{$gte: 10}", RATE),
    metric("cost", "{$lt: 1}", Some("an amount in USD")),
];

/// The threshold maps of the load files: each scenario's and each mix entry's.
fn load_maps<'a>(cx: &LintCx<'_, 'a>) -> impl Iterator<Item = &'a Node> {
    let loads = cx.project.sources.iter().filter(|source| source.kind == FileKind::Load);
    loads.flat_map(|source| {
        let entries = link::list(source.root, "mix").iter().filter_map(|entry| entry.get("thresholds"));
        source.root.get("thresholds").into_iter().chain(entries)
    })
}

/// Every threshold, with its metric.
fn thresholds<'a>(cx: &LintCx<'_, 'a>) -> Vec<(&'static Metric, &'a Entry)> {
    let known = |entry: &'a Entry| METRICS.iter().find(|metric| metric.name == entry.key).map(|metric| (metric, entry));
    load_maps(cx).flat_map(Node::entries).filter_map(known).collect()
}

/// A threshold on a metric that takes a plain number, with what the metric measures.
fn plain<'a>((metric, entry): (&'static Metric, &'a Entry)) -> Option<(&'static str, &'static str, &'a Entry)> {
    metric.plain.map(|measures| (metric.name, measures, entry))
}

/// Reports a threshold that is not an ordering matcher.
pub struct ThresholdMatchers;

impl Lint for ThresholdMatchers {
    fn code(&self) -> Code {
        Code::V2306
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        thresholds(cx).into_iter().flat_map(|(metric, entry)| self.entry(metric, entry)).collect()
    }
}

impl ThresholdMatchers {
    fn entry(&self, metric: &Metric, entry: &Entry) -> Vec<Diagnostic> {
        let (example, metric) = (metric.example, metric.name);
        let help = format!("write an ordering matcher: `{metric}: {example}`");
        if entry.value.as_scalar().is_some() {
            let message = format!("`{metric}` is a bare value: a threshold is a matcher");
            return vec![Diagnostic::new(self.code(), entry.value.span, message).label("not a matcher").help(help)];
        }
        if matches!(entry.value.value, Value::Map(_)) && entry.value.entries().is_empty() {
            let message = format!("`{metric}` is an empty threshold: it needs `$lt`, `$lte`, `$gt` or `$gte`");
            return vec![Diagnostic::new(self.code(), entry.value.span, message).label("no limit").help(help)];
        }
        let other = entry.value.entries().iter().filter(|matcher| !ORDERING.contains(&matcher.key.as_str()));
        let wrong = |matcher: &Entry| {
            let message =
                format!("`{}` is not an ordering matcher, so it cannot be a threshold on `{metric}`", matcher.key);
            let note = "a threshold is a limit: `$lt`, `$lte`, `$gt` or `$gte`";
            Diagnostic::new(self.code(), matcher.key_span, message)
                .label("not an ordering matcher")
                .help(&help)
                .note(note)
        };
        other.map(wrong).collect()
    }
}

/// Reports a unit on a threshold of `rps`, `iterations`, `outputTokens` or `cost`.
pub struct ThresholdUnits;

impl Lint for ThresholdUnits {
    fn code(&self) -> Code {
        Code::V2301
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        thresholds(cx).into_iter().filter_map(plain).flat_map(|threshold| self.entry(threshold)).collect()
    }
}

impl ThresholdUnits {
    fn entry(&self, (metric, measures, entry): (&str, &str, &Entry)) -> Vec<Diagnostic> {
        let limits = entry.value.entries().iter().filter(|matcher| ORDERING.contains(&matcher.key.as_str()));
        let united = limits.filter_map(|matcher| matcher.value.as_scalar().map(|scalar| (matcher, scalar)));
        let united = united.filter(|(_, scalar)| !scalar.text.contains("${") && scalar.text.parse::<f64>().is_err());
        let wrong = |(matcher, scalar): (&Entry, &vc_parser::Scalar)| {
            let message = format!("`{metric}` is {measures}: `{}` has a unit", scalar.text);
            let help = format!("write a number without a unit: `{metric}: {{{}: 10}}`", matcher.key);
            Diagnostic::new(self.code(), matcher.value.span, message).label("not a plain number").help(help)
        };
        united.map(wrong).collect()
    }
}
