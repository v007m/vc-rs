//! The tool calls `toolCalls` and `trajectory` compare: read from `of` and `expected`, matched
//! one to one by name and BFCL's argument rules ([`args`]).

use serde_json::{Map, Value};

use super::args;

/// The most calls either side may hold: matching them is quadratic.
const MOST: usize = 256;

/// One call: its tool's name and its arguments.
#[derive(Debug)]
pub struct Call {
    /// The tool's name.
    pub name: String,
    args: Args,
}

#[derive(Debug)]
enum Args {
    /// An expected call that names no arguments takes any.
    Any,
    Map(Map<String, Value>),
    /// A call whose arguments are text that is not a JSON map.
    Unread,
}

/// The calls `of` holds: a list of `{name, args}` maps, or tool names; with `flat`, a list
/// inside it is one turn's calls and counts as its calls, in order.
///
/// # Errors
///
/// When `of` is not a list, a call has no name, or there are too many.
pub fn sent(of: &Value, flat: bool) -> Result<Vec<Call>, String> {
    let items = list(of, "`of`", flat)?;
    items.into_iter().map(|item| call(item, "`of`", Args::Map(Map::new()))).collect::<Result<_, _>>().and_then(capped)
}

/// The calls `expected` holds: `{name, args?}` maps, or tool names, whose arguments are any.
///
/// # Errors
///
/// When it is missing or not a list, a call has no name or its `args` is not a map, or there
/// are too many.
pub fn expected(config: &Map<String, Value>) -> Result<Vec<Call>, String> {
    let value = config.get("expected").ok_or_else(|| "`expected` is missing".to_owned())?;
    let items = list(value, "`expected`", false)?;
    let read = |item: &Value| {
        let call = call(item, "`expected`", Args::Any)?;
        if matches!(call.args, Args::Unread) {
            return Err(format!("`expected` call `{}` has `args` that are not a map", call.name));
        }
        Ok(call)
    };
    items.into_iter().map(read).collect::<Result<_, _>>().and_then(capped)
}

/// Why `sent` is not `expected`, naming what differs but never an argument's value; `None` when
/// it is.
pub fn unmet(expected: &Call, sent: &Call) -> Option<String> {
    if expected.name != sent.name {
        return Some(format!("the tool is not `{}`", expected.name));
    }
    match (&expected.args, &sent.args) {
        (Args::Any, _) => None,
        (Args::Map(expected), Args::Map(sent)) => args::unmet(expected, sent),
        (Args::Map(_), _) => Some("its arguments are not a JSON map".to_owned()),
        (Args::Unread, _) => Some("the expected arguments are not a map".to_owned()),
    }
}

fn list<'v>(value: &'v Value, what: &str, flat: bool) -> Result<Vec<&'v Value>, String> {
    let Value::Array(items) = value else { return Err(format!("{what} is not a list of tool calls")) };
    if !flat {
        return Ok(items.iter().collect());
    }
    Ok(items.iter().flat_map(|item| item.as_array().map_or_else(|| vec![item], |turn| turn.iter().collect())).collect())
}

/// A call from a name or a `{name, args}` map; `missing` stands in for absent or null `args`.
fn call(item: &Value, what: &str, missing: Args) -> Result<Call, String> {
    let (name, args) = match item {
        Value::String(name) => (Some(name.as_str()), None),
        Value::Object(fields) => (fields.get("name").and_then(Value::as_str), fields.get("args")),
        _ => (None, None),
    };
    let name = name.ok_or_else(|| format!("{what} holds a call with no tool name"))?.to_owned();
    let args = match args {
        None | Some(Value::Null) => missing,
        Some(Value::Object(map)) => Args::Map(map.clone()),
        Some(Value::String(text)) => serde_json::from_str(text).map_or(Args::Unread, Args::Map),
        Some(_) => Args::Unread,
    };
    Ok(Call { name, args })
}

fn capped(calls: Vec<Call>) -> Result<Vec<Call>, String> {
    if calls.len() > MOST { Err(format!("there are more than {MOST} calls to compare")) } else { Ok(calls) }
}

/// The most expected calls that meet distinct sent ones, by augmenting paths (Kuhn): for each
/// expected call, the sent call it is paired with.
pub fn paired(expected: &[Call], sent: &[Call]) -> Vec<Option<usize>> {
    let meets = expected.iter().map(|want| sent.iter().map(|call| unmet(want, call).is_none()).collect()).collect();
    let mut pairing = Pairing { meets, owner: vec![None; sent.len()] };
    for at in 0..expected.len() {
        let mut seen = vec![false; sent.len()];
        let _: bool = pairing.augment(at, &mut seen);
    }
    let mut pairs = vec![None; expected.len()];
    for (sent_at, owner) in pairing.owner.iter().enumerate() {
        if let Some(expected_at) = owner {
            pairs[*expected_at] = Some(sent_at);
        }
    }
    pairs
}

/// Which expected call meets which sent one, and the expected call each sent one is paired with.
struct Pairing {
    meets: Vec<Vec<bool>>,
    owner: Vec<Option<usize>>,
}

impl Pairing {
    /// Pairs expected call `at`, moving earlier pairs along a path when that frees a sent call.
    fn augment(&mut self, at: usize, seen: &mut [bool]) -> bool {
        for sent_at in 0..seen.len() {
            if !self.meets[at][sent_at] || seen[sent_at] {
                continue;
            }
            seen[sent_at] = true;
            if self.owner[sent_at].is_none_or(|other| self.augment(other, seen)) {
                self.owner[sent_at] = Some(at);
                return true;
            }
        }
        false
    }
}

/// Expected calls met in order by sent ones, each after the last (a greedy subsequence): for
/// each expected call, the sent call it is paired with.
pub fn in_order(expected: &[Call], sent: &[Call]) -> Vec<Option<usize>> {
    let mut from = 0;
    expected
        .iter()
        .map(|want| {
            let found = (from..sent.len()).find(|&at| unmet(want, &sent[at]).is_none());
            if let Some(at) = found {
                from = at + 1;
            }
            found
        })
        .collect()
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
