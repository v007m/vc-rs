//! Which of a matcher, a literal object and the old spelling of a matcher a map is (D846), and
//! what is said of the last two: plain keys are the author's data, `$` keys are Vibranium's.

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::Matcher;
use vc_parser::Entry;

use super::{OnList, bare, calls};
use crate::parts::{At, Cx};
use crate::shapes::Unit;
use crate::value;

/// What a map's keys make it.
pub(super) enum Class<'e> {
    /// Only `$` matcher keys.
    Matcher,
    /// Only bare matcher names (`{gt: 1}`): a matcher as it was written before D846.
    Bare,
    /// Only plain keys, or directives (`$cel`): a literal object.
    Literal,
    /// `$` matcher keys beside others; the first of the others.
    Mixed(&'e Entry),
}

/// The class of the map with `entries`.
pub(super) fn classify(entries: &[Entry]) -> Class<'_> {
    let dollar = |entry: &Entry| entry.key.starts_with('$') && !value::is_directive(&entry.key);
    if entries.iter().any(dollar) {
        return entries.iter().find(|entry| !dollar(entry)).map_or(Class::Matcher, Class::Mixed);
    }
    if !entries.is_empty() && entries.iter().all(|entry| bare(&entry.key).is_some()) {
        return Class::Bare;
    }
    Class::Literal
}

/// A map of plain keys, which is data and not a matcher.
pub(super) struct Literal;

/// The matcher a map of matcher keys lowers to, or [`Literal`] for a literal object. A bare map is
/// the old spelling, read as the matcher with a V1019; where `fallback` is set, a bare map whose
/// arguments do not fit its matchers is a literal object instead (`{type: card}`).
pub(super) fn keyed(
    cx: &mut Cx<'_>,
    at: At<'_>,
    (entries, unit): (&[Entry], Unit),
) -> Result<Option<Matcher>, Literal> {
    match classify(entries) {
        Class::Bare if fields_of_a_list_item(entries, unit) => Err(Literal),
        Class::Matcher => Ok(calls(cx, at, (entries, unit))),
        Class::Mixed(stray) => Ok(mixed(cx, stray)),
        Class::Bare => Ok(old_spelling(cx, at, (entries, unit))),
        Class::Literal => Err(Literal),
    }
}

/// Whether a bare map on a list of messages or errors names a matcher that compares one value
/// (`type`, `gt`): on a list those are an item's fields (`{type: join}`), not the old spelling of a
/// matcher, so nothing is migrated and the map is V2306 for naming no list matcher.
fn fields_of_a_list_item(entries: &[Entry], unit: Unit) -> bool {
    matches!(unit, Unit::Messages | Unit::Errors)
        && entries.iter().any(|entry| bare(&entry.key).is_some_and(|kind| kind.list == OnList::Scalar))
}

/// V2216 at `stray`, a plain key beside `$` matchers.
fn mixed(cx: &mut Cx<'_>, stray: &Entry) -> Option<Matcher> {
    let message = format!("`{}` is a plain key in a map of `$` matchers", stray.key);
    let diagnostic = Diagnostic::new(Code::V2216, stray.key_span, message)
        .label("data or matcher?")
        .note("plain keys are your data and `$` keys are Vibranium's; one map cannot be both")
        .help("put the matchers in one map and the data in another, or write the object whole as `$eq: {…}`");
    cx.push(diagnostic);
    None
}

/// What reading a bare map as matchers gave: the matcher, if it held, and what was said.
struct Tried {
    found: Option<Matcher>,
    diagnostics: Diagnostics,
}

/// The bare map `entries` read as `$` matchers, its problems kept apart.
fn tried(cx: &mut Cx<'_>, at: At<'_>, (entries, unit): (&[Entry], Unit)) -> Tried {
    let written = prefixed(entries);
    let mut scratch = Cx {
        text: cx.text,
        strings: &mut *cx.strings,
        cel_seen: &mut *cx.cel_seen,
        tools: cx.tools,
        steps: cx.steps.clone(),
        diagnostics: Diagnostics::new(),
    };
    let found = calls(&mut scratch, at, (&written, unit));
    Tried { found, diagnostics: scratch.diagnostics }
}

/// A bare map read as a matcher, with V1019; the literal object it is when it cannot be one
/// and a literal is a possible value there (no unit).
fn old_spelling(cx: &mut Cx<'_>, at: At<'_>, (entries, unit): (&[Entry], Unit)) -> Option<Matcher> {
    let read = tried(cx, at, (entries, unit));
    if unit == Unit::Plain && cannot_be_a_matcher(&read) {
        return super::plain(cx, at);
    }
    cx.diagnostics.extend(read.diagnostics);
    cx.diagnostics.extend(prefix_matchers(cx.text, entries));
    read.found
}

/// Whether the bare map read as matchers is data after all: it failed, or an argument is wrong
/// with no fix at all. An error that has one, certain or suggested (`int`, `bool`, `2XX`), is a near
/// miss, so it stays the old spelling and both fixes are offered (D897, D952).
fn cannot_be_a_matcher(read: &Tried) -> bool {
    let errors: Vec<_> =
        read.diagnostics.iter().filter(|found| found.is_error() && found.code != Code::V1019).collect();
    errors.iter().any(|found| found.fixes.is_empty()) || (read.found.is_none() && errors.is_empty())
}

/// A status map of bare matcher names: always matchers, so its problems are reported as they are.
pub(super) fn old_status(cx: &mut Cx<'_>, at: At<'_>, entries: &[Entry]) -> Option<Matcher> {
    let read = tried(cx, at, (entries, Unit::Plain));
    cx.diagnostics.extend(read.diagnostics);
    cx.diagnostics.extend(prefix_matchers(cx.text, entries));
    read.found
}

/// V1019 for a map of bare matcher names, with the certain fix that writes each with its `$`.
pub(super) fn prefix_matchers(text: &str, entries: &[Entry]) -> Option<Diagnostic> {
    let names: Vec<String> = entries.iter().map(|entry| format!("${}", entry.key)).collect();
    let first = entries.first()?.key_span;
    let message = format!(
        "matchers start with `$`: write {}",
        names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
    );
    let edits: Vec<TextEdit> = entries.iter().filter_map(|entry| dollar(text, entry)).collect();
    let fix = Fix::certain(
        format!("Write {}", names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")),
        edits,
    );
    let help = "a plain key is your data and a `$` key is a matcher; to compare an object whose keys are all matcher names, write `$eq: {…}`";
    Some(Diagnostic::new(Code::V1019, first, message).label("old spelling").help(help).fix(fix))
}

/// The entries with each key written with its `$`, spans kept.
fn prefixed(entries: &[Entry]) -> Vec<Entry> {
    let with = |entry: &Entry| {
        let mut written = entry.clone();
        written.key = format!("${}", entry.key);
        written
    };
    entries.iter().map(with).collect()
}

/// The edit that writes `entry`'s key with a `$`, inside its quotes when it has them.
fn dollar(text: &str, entry: &Entry) -> Option<TextEdit> {
    let written = text.get(entry.key_span.byte_range())?;
    let quote = written.chars().next().filter(|mark| matches!(mark, '"' | '\''));
    let new = quote.map_or_else(|| format!("${}", entry.key), |mark| format!("{mark}${}{mark}", entry.key));
    Some(TextEdit::replace(entry.key_span, new))
}
