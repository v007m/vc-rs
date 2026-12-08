//! Matchers (see Checks and matchers, D846): a map whose keys all start with `$` (`$gt`, `$in`)
//! is a matcher, a map of plain keys is a literal object that must be equal, and a map of both is
//! V2216. Each matcher's argument is checked here, and a wrong one is V2306; an unknown `$` key
//! is V1004. A map of bare matcher names (`{gt: 1}`) is the old spelling of a matcher: V1019.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Matcher, MatcherArg, MatcherCall, SourceSpan};
use vc_parser::{Entry, Value};

use crate::parts::{At, Cx};
use crate::shapes::Unit;
use crate::suggest::{self, Misspelling};
use crate::value;

use classify::Class;

mod args;
mod classify;
mod errors;
mod messages;
mod nested;

pub use messages::checks as message_checks;

/// The matcher `key` names, written `$gt` or, as before D846, `gt`.
fn kind_of(key: &str) -> Option<&'static Kind> {
    find(key).or_else(|| bare(key))
}

/// What a matcher takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arg {
    /// Any value: `contains`.
    Value,
    /// A value compared in the unit: `eq`, `gt`, `lt`.
    Ordered,
    /// Two values compared in the unit: `between`.
    Range,
    /// A list of values: `in`.
    List,
    /// One of a list of words: `type`, `format`.
    Word(&'static [&'static str]),
    /// `true` or `false`: `exists`, `empty`.
    Flag,
    /// A number or a matcher: `length`.
    Length,
    /// A regular expression.
    Regex,
    /// A matcher: `every`, `not`.
    Nested,
    /// A list of matchers: `allOf`, `anyOf`.
    Several,
}

const TYPES: &[&str] = &["string", "number", "integer", "boolean", "object", "array", "null"];
const FORMATS: &[&str] = &["email", "uuid", "uri", "date", "dateTime", "ipv4"];

/// What a matcher does with the list a `[*]` path yields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnList {
    /// Checks the list as a whole: `eq`, `contains`, `length`; `every` checks each element.
    Whole,
    /// Compares one value, which a list never is: `gt`, `regex`, `in` (V2306).
    Scalar,
    /// Hands the list to its inner matchers: `not`, `allOf`, `anyOf`.
    Inner,
}

/// One matcher: its name, what it takes and what it does with a list.
#[derive(Debug)]
struct Kind {
    name: &'static str,
    arg: Arg,
    list: OnList,
}

impl Kind {
    /// The name without its `$`: what a compiled matcher call is called.
    fn plain(&self) -> &'static str {
        self.name.trim_start_matches('$')
    }
}

const fn kind(name: &'static str, arg: Arg, list: OnList) -> Kind {
    Kind { name, arg, list }
}

/// Every matcher.
const MATCHERS: &[Kind] = &[
    kind("$eq", Arg::Ordered, OnList::Whole),
    kind("$ne", Arg::Ordered, OnList::Whole),
    kind("$gt", Arg::Ordered, OnList::Scalar),
    kind("$gte", Arg::Ordered, OnList::Scalar),
    kind("$lt", Arg::Ordered, OnList::Scalar),
    kind("$lte", Arg::Ordered, OnList::Scalar),
    kind("$between", Arg::Range, OnList::Scalar),
    kind("$in", Arg::List, OnList::Scalar),
    kind("$notIn", Arg::List, OnList::Scalar),
    kind("$type", Arg::Word(TYPES), OnList::Scalar),
    kind("$exists", Arg::Flag, OnList::Whole),
    kind("$empty", Arg::Flag, OnList::Whole),
    kind("$length", Arg::Length, OnList::Whole),
    kind("$contains", Arg::Value, OnList::Whole),
    kind("$startsWith", Arg::Value, OnList::Scalar),
    kind("$endsWith", Arg::Value, OnList::Scalar),
    kind("$regex", Arg::Regex, OnList::Scalar),
    kind("$format", Arg::Word(FORMATS), OnList::Scalar),
    kind("$every", Arg::Nested, OnList::Whole),
    kind("$some", Arg::Nested, OnList::Whole),
    kind("$none", Arg::Nested, OnList::Whole),
    kind("$not", Arg::Nested, OnList::Inner),
    kind("$allOf", Arg::Several, OnList::Inner),
    kind("$anyOf", Arg::Several, OnList::Inner),
];

/// The matcher written `$name`.
fn find(key: &str) -> Option<&'static Kind> {
    MATCHERS.iter().find(|kind| kind.name == key)
}

/// The matcher a bare `name` (`gt`) was the old spelling of; the model keeps the bare name.
fn bare(name: &str) -> Option<&'static Kind> {
    MATCHERS.iter().find(|kind| kind.plain() == name)
}

/// A list a check reads entry by entry: the unit of the list, the unit of one entry under
/// `every`, `some` and `none`, and how a value in either is lowered.
struct Listed {
    list: Unit,
    each: Unit,
    lower: Lower,
}

/// Lowers the value at `at`, in the list's unit or its entry's.
type Lower = fn(&mut Cx<'_>, At<'_>, Unit) -> Option<Matcher>;

/// Every such list: `expect.errors` (D345) and a stream call's messages (D380).
const LISTED: &[Listed] = &[
    Listed { list: Unit::Errors, each: Unit::Error, lower: errors::expected },
    Listed { list: Unit::Messages, each: Unit::Message, lower: messages::expected },
];

/// The list whose own unit, or whose entry's, `unit` is.
fn listed(unit: Unit) -> Option<&'static Listed> {
    LISTED.iter().find(|listed| listed.list == unit || listed.each == unit)
}

/// A matcher's argument, where it is written and the unit it compares in.
#[derive(Clone, Copy)]
struct Spot<'n> {
    at: At<'n>,
    unit: Unit,
    name: &'n str,
}

/// The matcher or literal at `at`, comparing in `unit`. A map of plain keys is a literal object
/// and one of `$` keys a matcher; a map of both is V2216 (D846).
pub fn matcher(cx: &mut Cx<'_>, at: At<'_>, unit: Unit) -> Option<Matcher> {
    if let Some(listed) = listed(unit) {
        return (listed.lower)(cx, at, unit);
    }
    let Value::Map(entries) = &at.node.value else { return literal(cx, at, unit) };
    classify::keyed(cx, at, (entries, unit)).unwrap_or_else(|_| plain(cx, at))
}

/// A literal object or list: its value, once no matcher is found below it (V2217).
fn plain(cx: &mut Cx<'_>, at: At<'_>) -> Option<Matcher> {
    nested::check(cx, at.node);
    value::lower(cx, at).map(Matcher::Equals)
}

/// A scalar literal: under a unit (`size: 32b`, `total: 200ms`) it is read in that unit and
/// compared as `eq`, so it meets the measured number; anywhere else it is compared as written.
fn literal(cx: &mut Cx<'_>, at: At<'_>, unit: Unit) -> Option<Matcher> {
    if at.node.as_scalar().is_none() {
        return plain(cx, at);
    }
    if unit == Unit::Plain {
        return value::lower(cx, at).map(Matcher::Equals);
    }
    let arg = args::ordered(cx, Spot { at, unit, name: "eq" })?;
    Some(Matcher::All(vec![MatcherCall { name: "eq".to_owned(), arg, span: at.node.span }]))
}

/// A status's matcher: a map there is never a literal, so each of its keys must be a matcher,
/// and it needs at least one (V2303).
pub fn status(cx: &mut Cx<'_>, at: At<'_>) -> Option<Matcher> {
    let Value::Map(entries) = &at.node.value else { return matcher(cx, at, Unit::Plain) };
    if entries.is_empty() {
        return empty_status(cx, at, "a status map needs at least one matcher");
    }
    match classify::classify(entries) {
        Class::Bare => classify::old_status(cx, at, entries),
        Class::Literal => calls(cx, at, (entries, Unit::Plain)),
        Class::Matcher | Class::Mixed(_) => classify::keyed(cx, at, (entries, Unit::Plain)).ok().flatten(),
    }
}

/// V2303 for a status map or list that checks nothing (`{}`, `[]`).
pub fn empty_status(cx: &mut Cx<'_>, at: At<'_>, message: &str) -> Option<Matcher> {
    let diagnostic = Diagnostic::new(Code::V2303, at.node.span, message)
        .label("checks nothing")
        .help("write a code (`201`), a class (`2xx`), a list, or a matcher such as `{$in: [200, 201]}`");
    cx.push(diagnostic);
    None
}

fn calls(cx: &mut Cx<'_>, at: At<'_>, (entries, unit): (&[Entry], Unit)) -> Option<Matcher> {
    let calls: Vec<_> = entries.iter().map(|entry| call(cx, at, (entry, unit))).collect();
    calls.into_iter().collect::<Option<Vec<_>>>().map(Matcher::All)
}

/// Reports each scalar matcher in `matcher`, written at the `[*]` path `key`, as V2306. `not`,
/// `allOf` and `anyOf` hand the list on; `every`, `some` and `none` see each element.
pub fn on_list(cx: &mut Cx<'_>, matcher: &Matcher, key: &str) {
    let Matcher::All(calls) = matcher else { return };
    for call in calls {
        match (bare(&call.name).map(|kind| kind.list), &call.arg) {
            (Some(OnList::Scalar), _) => cx.push(scalar_on_list(call, key)),
            (Some(OnList::Inner), MatcherArg::Matcher(inner)) => on_list(cx, inner, key),
            (Some(OnList::Inner), MatcherArg::Matchers(all)) => all.iter().for_each(|inner| on_list(cx, inner, key)),
            _ => {}
        }
    }
}

fn scalar_on_list(call: &MatcherCall, key: &str) -> Diagnostic {
    let message = format!("`${}` compares one value, but `{key}` is a list", call.name);
    let help = format!("to check each element, put it under `$every:`, as in `{{$every: {{${}: …}}}}`", call.name);
    Diagnostic::new(Code::V2306, call.span, message).label("not a list matcher").help(help)
}

/// Every matcher's key, `$` first, in docs order.
pub fn names() -> impl Iterator<Item = &'static str> {
    MATCHERS.iter().map(|kind| kind.name)
}

fn call(cx: &mut Cx<'_>, at: At<'_>, (entry, unit): (&Entry, Unit)) -> Option<MatcherCall> {
    let Some(kind) = find(&entry.key) else {
        let message = format!("unknown matcher `{}`", entry.key);
        let diagnostic = Diagnostic::new(Code::V1004, entry.key_span, message).label("not a matcher");
        let names: Vec<&str> = names().collect();
        let word = format!("${}", entry.key.trim_start_matches('$'));
        cx.push(suggest::hint(diagnostic, &Misspelling { word: &word, span: entry.key_span, known: &names }));
        return None;
    };
    let spot = Spot { at: at.child(&entry.value), unit: inner(unit, kind), name: &entry.key };
    let arg = args::argument(cx, spot, kind.arg)?;
    Some(MatcherCall {
        name: kind.plain().to_owned(),
        arg,
        span: SourceSpan::new(entry.key_span.file, entry.key_span.start, entry.value.span.end),
    })
}

/// The unit `kind`'s argument compares in: on a list read entry by entry (`expect.errors`),
/// `every`, `some` and `none` see each entry, while `not`, `allOf` and `anyOf` see the list.
fn inner(unit: Unit, kind: &Kind) -> Unit {
    let each = kind.arg == Arg::Nested && kind.list == OnList::Whole;
    let list = LISTED.iter().find(|listed| listed.list == unit).filter(|_| each);
    list.map_or(unit, |listed| listed.each)
}

#[cfg(test)]
mod tests {
    use super::{Arg, MATCHERS, OnList, bare, find};

    #[test]
    fn knows_every_matcher_of_the_syntax_reference_once() {
        assert_eq!(MATCHERS.len(), 24);
        let mut names: Vec<_> = MATCHERS.iter().map(|kind| kind.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), MATCHERS.len());
        assert_eq!(find("$between").map(|kind| kind.arg), Some(Arg::Range));
        assert!(find("$betwen").is_none() && find("between").is_none());
        assert_eq!(bare("between").map(|kind| kind.name), Some("$between"));
    }

    #[test]
    fn only_not_all_of_and_any_of_hand_a_list_on() {
        let inner: Vec<_> = MATCHERS.iter().filter(|kind| kind.list == OnList::Inner).map(|kind| kind.name).collect();
        assert_eq!(inner, ["$not", "$allOf", "$anyOf"]);
        for name in ["$in", "$notIn", "$type", "$gt", "$regex", "$format"] {
            assert_eq!(find(name).map(|kind| kind.list), Some(OnList::Scalar), "{name}");
        }
    }
}
