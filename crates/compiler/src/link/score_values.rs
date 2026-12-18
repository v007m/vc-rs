//! The values of an `expect.scores` entry (D1195–D1206). `threshold` and `weight` are literal
//! numbers, so whether an entry gates is known at `vc check`; a scorer's own numbers may be a
//! `${…}` instead. A literal that is not a number, or a `refused` that is not `true` or `false`,
//! is V2302; a number out of its range, a count range that runs backwards, a `choice` value none
//! of its options, more than 26 options, and a judge's `samples` outside 1 to 32 are V2218; a literal `match` pattern that does not
//! compile is V2306. A value rendered at run time is the scorer's to judge.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::ScorerName;
use vc_parser::{Entry, Node, ScalarKind};

use super::scores::OWN_KEYS;
use crate::suggest;

/// A number from 0, up to `max` when there is one, that is `literal` or may be a template.
struct Bound {
    key: &'static str,
    max: Option<f64>,
    literal: bool,
}

const BOUNDS: [Bound; 5] = [
    Bound { key: "threshold", max: Some(1.0), literal: true },
    Bound { key: "weight", max: None, literal: true },
    Bound { key: "tolerance", max: None, literal: false },
    Bound { key: "relative", max: None, literal: false },
    Bound { key: "limit", max: Some(1.0), literal: false },
];

/// A check of one scorer's own keys.
type OwnCheck = fn(&Node) -> Vec<Diagnostic>;

/// The checks only one scorer's keys need.
const OWN_CHECKS: [(ScorerName, OwnCheck); 7] = [
    (ScorerName::Match, patterns),
    (ScorerName::Constraints, counts),
    (ScorerName::Refusal, refused),
    (ScorerName::Choice, choice),
    (ScorerName::Choice, choice_order),
    (ScorerName::ToolCalls, call_order),
    (ScorerName::Judge, samples),
];

/// The words of a `toolCalls` score's `order`.
const CALL_ORDERS: [&str; 2] = ["any", "strict"];

/// The most options a `choice` score takes, one per letter (D1206).
const MOST_OPTIONS: usize = 26;

/// The most times a judge is asked for one score (D1241).
const MOST_SAMPLES: i64 = 32;

/// The options of a `choice` score that writes none.
const LETTERS: [&str; 4] = ["A", "B", "C", "D"];

/// The count keys of a `constraints` score.
const COUNTS: [&str; 3] = ["words", "sentences", "paragraphs"];

/// The problems of the values of `node`, an entry of `scorer`.
pub fn check(node: &Node, scorer: ScorerName) -> Vec<Diagnostic> {
    let takes = |key: &str| OWN_KEYS.contains(&key) || scorer.keys().allowed.contains(&key);
    let bounded = BOUNDS.iter().filter(|bound| takes(bound.key));
    let mut found: Vec<Diagnostic> =
        bounded.filter_map(|bound| node.entry(bound.key).and_then(|entry| number(entry, bound))).collect();
    let own = OWN_CHECKS.iter().filter(|(name, _)| *name == scorer);
    found.extend(own.flat_map(|(_, check)| check(node)));
    found
}

/// Whether `node` is a text holding a `${…}`, rendered when the call is judged.
fn templated(node: &Node) -> bool {
    node.as_str().is_some_and(|text| text.contains("${"))
}

/// The literal text of `node`: a scalar with no `${…}`.
fn literal(node: &Node) -> Option<&str> {
    node.as_scalar().filter(|_| !templated(node)).map(|scalar| scalar.text.as_str())
}

/// V2302 at a value of `bound` that is no number, V2218 at one out of its range.
fn number(entry: &Entry, bound: &Bound) -> Option<Diagnostic> {
    let scalar = entry.value.as_scalar().filter(|scalar| matches!(scalar.kind, ScalarKind::Int | ScalarKind::Float));
    let Some(value) = scalar.and_then(|scalar| scalar.text.parse::<f64>().ok()) else {
        return (bound.literal || !templated(&entry.value)).then(|| not_a_number(entry, bound));
    };
    let inside = value >= 0.0 && bound.max.is_none_or(|max| value <= max);
    let written = entry.value.as_scalar().map_or("", |scalar| scalar.text.as_str());
    let message = format!("`{}` is {}, found `{written}`", bound.key, range(bound));
    (!inside).then(|| Diagnostic::new(Code::V2218, entry.value.span, message).label("out of range"))
}

fn not_a_number(entry: &Entry, bound: &Bound) -> Diagnostic {
    let key = bound.key;
    let (message, help) = if bound.literal {
        (
            format!("`{key}` is a literal number"),
            format!("whether an entry gates is known at `vc check`: write {}", range(bound)),
        )
    } else {
        (format!("`{key}` is a number"), format!("write {}, or a `${{…}}` that gives one", range(bound)))
    };
    Diagnostic::new(Code::V2302, entry.value.span, message).label("not a number").help(help)
}

const fn range(bound: &Bound) -> &'static str {
    if bound.max.is_some() { "a number from 0 to 1" } else { "a number from 0 up" }
}

/// V2302 at a `refused` that is neither `true`, `false` nor a `${…}`.
fn refused(node: &Node) -> Vec<Diagnostic> {
    let Some(value) = node.get("refused") else { return Vec::new() };
    let flag = value.as_scalar().is_some_and(|scalar| scalar.kind == ScalarKind::Bool);
    if flag || templated(value) {
        return Vec::new();
    }
    let diagnostic = Diagnostic::new(Code::V2302, value.span, "`refused` is `true` or `false`").label("not a flag");
    vec![diagnostic.help("write `refused: true` when the answer must refuse, `false` when it must not")]
}

/// V2218 at the `min` of a count range above its `max`.
fn counts(node: &Node) -> Vec<Diagnostic> {
    let bound = |range: &Node, key| range.get(key).and_then(literal).and_then(|text| text.parse::<u64>().ok());
    let backwards = COUNTS
        .iter()
        .filter_map(|key| Some((*key, node.get(key)?)))
        .filter(|(_, range)| bound(range, "min").zip(bound(range, "max")).is_some_and(|(min, max)| min > max));
    let at = |range: &Node| range.get("min").map_or(range.span, |min| min.span);
    let diagnostic = |key: &str, range: &Node| {
        Diagnostic::new(Code::V2218, at(range), format!("`{key}.min` is more than `{key}.max`"))
    };
    let help = "swap them, or write one count for an exact one: `words: 100`";
    backwards.map(|(key, range)| diagnostic(key, range).label("more than `max`").help(help)).collect()
}

/// V2218 at more than 26 options, and at a literal `value` none of the literal options is.
fn choice(node: &Node) -> Vec<Diagnostic> {
    let options = node.get("options");
    let listed = options.map(Node::items).unwrap_or_default();
    if let Some(options) = options.filter(|_| listed.len() > MOST_OPTIONS) {
        let message = format!("a `choice` score takes at most {MOST_OPTIONS} options, found {}", listed.len());
        return vec![Diagnostic::new(Code::V2218, options.span, message).label("one per letter at most")];
    }
    let texts: Option<Vec<&str>> =
        if options.is_some() { listed.iter().map(literal).collect() } else { Some(LETTERS.to_vec()) };
    let (Some(texts), Some(value)) = (texts, node.get("value")) else { return Vec::new() };
    let Some(picked) = literal(value).filter(|picked| !texts.iter().any(|text| text.eq_ignore_ascii_case(picked)))
    else {
        return Vec::new();
    };
    let diagnostic = Diagnostic::new(Code::V2218, value.span, format!("`{picked}` is none of the options"));
    vec![diagnostic.label("not an option").help(format!("the options are {}", suggest::quoted(&texts)))]
}

/// V2302 at a `choice` score's `order` that is neither a list of whole numbers nor a `${…}`,
/// such as `${var.asked.order}` (D1459).
fn choice_order(node: &Node) -> Vec<Diagnostic> {
    let Some(order) = node.get("order").filter(|order| !templated(order)) else { return Vec::new() };
    let whole = |item: &Node| item.as_scalar().is_some_and(|scalar| scalar.kind == ScalarKind::Int);
    if !order.items().is_empty() && order.items().iter().all(whole) {
        return Vec::new();
    }
    let diagnostic = Diagnostic::new(Code::V2302, order.span, "a `choice` score's `order` is a list of whole numbers");
    vec![diagnostic.label("not an order").help("write the order `shuffleChoices` gives: `order: ${var.asked.order}`")]
}

/// V2302 at a `toolCalls` score's `order` that is not `any` or `strict`.
fn call_order(node: &Node) -> Vec<Diagnostic> {
    let Some(order) = node.get("order").filter(|order| !templated(order)) else { return Vec::new() };
    let text = literal(order);
    if text.is_some_and(|text| CALL_ORDERS.contains(&text)) {
        return Vec::new();
    }
    let message = format!("expected one of {}, found `{}`", suggest::quoted(&CALL_ORDERS), text.unwrap_or("a list"));
    let diagnostic = Diagnostic::new(Code::V2302, order.span, message).label("not a known value");
    let Some(text) = text else { return vec![diagnostic] };
    vec![suggest::hint(diagnostic, &suggest::Misspelling { word: text, span: order.span, known: &CALL_ORDERS })]
}

/// V2218 at a `samples` outside 1 to 32.
fn samples(node: &Node) -> Vec<Diagnostic> {
    let Some(value) = node.get("samples") else { return Vec::new() };
    let Some(count) = literal(value).and_then(|text| text.parse::<i64>().ok()) else { return Vec::new() };
    if (1..=MOST_SAMPLES).contains(&count) {
        return Vec::new();
    }
    let message = format!("`samples` is from 1 to {MOST_SAMPLES}, found `{count}`");
    let diagnostic = Diagnostic::new(Code::V2218, value.span, message).label("out of range");
    vec![diagnostic.help(format!("ask the judge from 1 to {MOST_SAMPLES} times; each sample is one call"))]
}

/// V2306 at each literal pattern of a `match` score in `regex` mode that does not compile.
fn patterns(node: &Node) -> Vec<Diagnostic> {
    let Some(value) = node.get("value").filter(|_| node.get("mode").and_then(Node::as_str) == Some("regex")) else {
        return Vec::new();
    };
    let written = if value.items().is_empty() { std::slice::from_ref(value) } else { value.items() };
    written.iter().filter_map(invalid).collect()
}

fn invalid(pattern: &Node) -> Option<Diagnostic> {
    let error = regex::Regex::new(literal(pattern)?).err()?;
    let reason = error.to_string().lines().last().unwrap_or_default().trim().to_owned();
    let message = format!("`value` has an invalid pattern: {reason}");
    Some(Diagnostic::new(Code::V2306, pattern.span, message).label("does not compile"))
}
