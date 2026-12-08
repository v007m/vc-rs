//! What each matcher's argument takes and how it is lowered; a wrong one is V2306.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{Duration, MatcherArg, Size, TemplateValue};
use vc_parser::{Node, ScalarKind, Value};

use super::{Arg, Spot, matcher};
use crate::parts::Cx;
use crate::shapes::Unit;
use crate::suggest::{self, Misspelling};
use crate::value;

pub(super) fn argument(cx: &mut Cx<'_>, spot: Spot<'_>, kind: Arg) -> Option<MatcherArg> {
    match kind {
        Arg::Value => value::lower(cx, spot.at).map(MatcherArg::Value),
        Arg::Ordered => ordered(cx, spot),
        Arg::Range => range(cx, spot),
        Arg::List => list(cx, spot),
        Arg::Word(words) => word(cx, spot, words),
        Arg::Flag => flag(cx, spot),
        Arg::Length => length(cx, spot),
        Arg::Regex => regex(cx, spot),
        Arg::Nested => matcher(cx, spot.at, spot.unit).map(|m| MatcherArg::Matcher(Box::new(m))),
        Arg::Several => several(cx, spot),
    }
}

/// A value compared in the spot's unit; a template is compared as written. A bare `0` is zero
/// in any unit (`size: {ne: 0}`, `connect: {eq: 0}`); any other bare number needs its unit.
pub(super) fn ordered(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    let node = spot.at.node;
    let text = node.as_scalar().map(|s| s.text.as_str()).filter(|text| !text.contains("${"));
    match (spot.unit, text) {
        (Unit::Duration, Some("0")) => Some(MatcherArg::Duration(Duration::new(std::time::Duration::ZERO))),
        (Unit::Size, Some("0")) => Some(MatcherArg::Size(Size::from_bytes(0))),
        (Unit::Duration, Some(text)) => {
            cx.check(vc_template::parse_duration(text, node.span)).map(MatcherArg::Duration)
        }
        (Unit::Size, Some(text)) => cx.check(vc_template::parse_size(text, node.span)).map(MatcherArg::Size),
        (Unit::Rate, Some(text)) => cx
            .check(vc_template::parse_rate(text, node.span))
            .map(|share| MatcherArg::Value(TemplateValue::Number(share))),
        _ => value::lower(cx, spot.at).map(MatcherArg::Value),
    }
}

fn range(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    let Value::Seq(items) = &spot.at.node.value else { return invalid(cx, spot, "needs a list of two values") };
    let [low, high] = items.as_slice() else { return invalid(cx, spot, "needs exactly two values, low and high") };
    let low = ordered(cx, Spot { at: spot.at.child(low), ..spot });
    let high = ordered(cx, Spot { at: spot.at.child(high), ..spot });
    Some(MatcherArg::Range(Box::new([low?, high?])))
}

fn list(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    if !matches!(spot.at.node.value, Value::Seq(_)) {
        return invalid(cx, spot, "needs a list of values");
    }
    value::lower(cx, spot.at).map(MatcherArg::Value)
}

/// Spellings of a word that other tools use, and the word they mean (F37). They are not old
/// spellings, so each is a suggestion (D952).
const ALIASES: [(&str, &str); 6] = [
    ("int", "integer"),
    ("bool", "boolean"),
    ("list", "array"),
    ("map", "object"),
    ("str", "string"),
    ("float", "number"),
];

fn word(cx: &mut Cx<'_>, spot: Spot<'_>, words: &'static [&'static str]) -> Option<MatcherArg> {
    let node = spot.at.node;
    let Some(text) = node.as_str() else { return not_a_word(cx, spot, words) };
    if !words.contains(&text) {
        let message = format!("`{}` does not know `{text}`", spot.name);
        let diagnostic = Diagnostic::new(Code::V2306, node.span, message);
        cx.push(unknown_word(diagnostic, (text, node.span), words));
        return None;
    }
    Some(MatcherArg::Value(TemplateValue::String(vc_model::Template {
        parts: vec![vc_model::Part::Literal(text.to_owned())],
    })))
}

/// A value that is not text; one of `words` written bare, such as `null`, which YAML reads as
/// no value, gets a certain fix that quotes it.
fn not_a_word(cx: &mut Cx<'_>, spot: Spot<'_>, words: &[&str]) -> Option<MatcherArg> {
    let node: &Node = spot.at.node;
    let message = format!("`{}` needs one of {}", spot.name, suggest::quoted(words));
    let diagnostic = Diagnostic::new(Code::V2306, node.span, message);
    let bare = node.as_scalar().map(|scalar| scalar.text.as_str()).filter(|text| words.contains(text));
    cx.push(match bare {
        Some(text) => diagnostic.help(format!("YAML reads a bare `{text}` as no value; quote it")).fix(Fix::certain(
            format!("Write `\"{text}\"`"),
            vec![TextEdit::replace(node.span, format!("\"{text}\""))],
        )),
        None => diagnostic,
    });
    None
}

/// `diagnostic` with the word `text` could be: another tool's spelling or a close word, as a
/// suggestion that lists the values.
fn unknown_word(diagnostic: Diagnostic, (text, span): (&str, vc_model::SourceSpan), words: &[&str]) -> Diagnostic {
    let alias = ALIASES.iter().find(|(spelt, to)| *spelt == text && words.contains(to));
    match alias {
        Some((_, to)) if span.byte_range().len() == text.len() => diagnostic
            .help(format!("write `{to}`"))
            .help(format!("expected one of {}", suggest::quoted(words)))
            .fix(suggest::fix(format!("Write `{to}`"), vec![TextEdit::replace(span, *to)], false)),
        _ => suggest::hint(diagnostic, &Misspelling { word: text, span, known: words }),
    }
}

fn flag(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    let flag = spot.at.node.as_scalar().filter(|s| s.kind == ScalarKind::Bool);
    let Some(flag) = flag else { return invalid(cx, spot, "takes `true` or `false`") };
    Some(MatcherArg::Value(TemplateValue::Bool(flag.text.eq_ignore_ascii_case("true"))))
}

fn length(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    match &spot.at.node.value {
        Value::Map(_) => matcher(cx, spot.at, Unit::Plain).map(|m| MatcherArg::Matcher(Box::new(m))),
        Value::Scalar(s) if s.kind == ScalarKind::Int || s.text.contains("${") => {
            value::lower(cx, spot.at).map(MatcherArg::Value)
        }
        _ => invalid(cx, spot, "takes a whole number or a matcher"),
    }
}

fn regex(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    let Some(pattern) = spot.at.node.as_str() else { return invalid(cx, spot, "takes a pattern") };
    if !pattern.contains("${")
        && let Err(error) = regex::Regex::new(pattern)
    {
        let reason = error.to_string().lines().last().unwrap_or_default().trim().to_owned();
        return invalid(cx, spot, &format!("has an invalid pattern: {reason}"));
    }
    value::lower(cx, spot.at).map(MatcherArg::Value)
}

fn several(cx: &mut Cx<'_>, spot: Spot<'_>) -> Option<MatcherArg> {
    let Value::Seq(items) = &spot.at.node.value else { return invalid(cx, spot, "needs a list of matchers") };
    let found: Vec<_> = items.iter().map(|item| matcher(cx, spot.at.child(item), spot.unit)).collect();
    found.into_iter().collect::<Option<Vec<_>>>().map(MatcherArg::Matchers)
}

/// Records V2306 at the argument and gives no argument.
fn invalid(cx: &mut Cx<'_>, spot: Spot<'_>, problem: &str) -> Option<MatcherArg> {
    let node: &Node = spot.at.node;
    cx.push(Diagnostic::new(Code::V2306, node.span, format!("`{}` {problem}", spot.name)));
    None
}
