//! Value rewrites for the agents policy by effect (D849): `run` and `writeDefinitions` are
//! `allow`, `ask` or `deny`, and `call` and `approve` method lists are one `call` map by effect.

use vc_model::{Access, Effect, Method};
use vc_parser::{Entry, Node, Value};

use super::{Folded, Written};

/// `run: true|false` is `run: allow|deny`; any other value stays.
pub fn run(node: &Node) -> Option<Written> {
    let access = match node.as_scalar()?.text.as_str() {
        "true" => Access::Allow,
        "false" => Access::Deny,
        _ => return None,
    };
    Some(vec![("run".to_owned(), access.word().to_owned())])
}

/// `writeDefinitions: true|false|ask` is `write: allow|deny|ask`; any other word moves with the key
/// and is refused there.
pub fn write(node: &Node) -> Option<Written> {
    let word = match node.as_scalar()?.text.as_str() {
        "true" => Access::Allow.word(),
        "false" => Access::Deny.word(),
        other => other,
    };
    Some(vec![("write".to_owned(), word.to_owned())])
}

/// `call: [GET]` and `approve: [POST]` are `call: {read: allow, change: ask}`; the lists are read
/// together, and `approve` goes. Only for the old list shape.
pub fn call(entries: &[Entry]) -> Option<Folded> {
    let own = methods(written(entries, "call")?)?;
    let approve = written(entries, "approve");
    let asked = approve.map_or(Some(Vec::new()), methods)?;
    Some(folded(&own, &asked, if approve.is_some() { &["approve"] } else { &[] }))
}

/// `approve: [POST]` with no `call` is `call: {change: ask}`.
pub fn approve(entries: &[Entry]) -> Option<Folded> {
    if written(entries, "call").is_some() {
        return None;
    }
    Some(folded(&[], &methods(written(entries, "approve")?)?, &[]))
}

fn written<'e>(entries: &'e [Entry], key: &str) -> Option<&'e Entry> {
    entries.iter().find(|entry| entry.key == key)
}

/// The methods of the list `entry` holds; `None` when it is not a list of known methods, which the
/// shape check reports.
fn methods(entry: &Entry) -> Option<Vec<Method>> {
    let Value::Seq(items) = &entry.value.value else { return None };
    items.iter().map(|item| Method::named(item.as_scalar()?.text.as_str())).collect()
}

fn folded(call: &[Method], approve: &[Method], gone: &'static [&'static str]) -> Folded {
    let parts: Vec<(Effect, Access, bool)> = Effect::ALL.iter().map(|&effect| judged(effect, call, approve)).collect();
    let shown = parts.iter().filter(|(_, access, certain)| *access != Access::Deny || !certain);
    let map = shown.map(|(effect, access, _)| format!("{}: {}", effect.key(), access.word())).collect::<Vec<_>>();
    let certain = parts.iter().all(|(_, _, certain)| *certain);
    Folded { written: vec![("call".to_owned(), format!("{{{}}}", map.join(", ")))], gone, certain }
}

/// What `effect` is under the old lists: allowed when its methods are all in `call`, asking when
/// they are all in `approve`, denied when none is in either. `HEAD` and `OPTIONS` count only when a
/// list names them, so `call: [GET]` allows `read`. Methods split between the lists, or
/// left out of both, give the most restrictive of them, and the answer is a guess.
fn judged(effect: Effect, call: &[Method], approve: &[Method]) -> (Effect, Access, bool) {
    let written = |method: &Method| call.contains(method) || approve.contains(method);
    let methods: Vec<Method> = effect
        .methods()
        .iter()
        .copied()
        .filter(|method| !matches!(method, Method::Head | Method::Options) || written(method))
        .collect();
    let allowed = methods.iter().filter(|method| call.contains(method)).count();
    let asked = methods.iter().filter(|method| !call.contains(method) && approve.contains(method)).count();
    let (access, certain) = match (allowed, asked, methods.len()) {
        (all, _, len) if all == len => (Access::Allow, true),
        (0, all, len) if all == len => (Access::Ask, true),
        (0, 0, _) => (Access::Deny, true),
        (_, ask, len) if allowed + ask == len && ask > 0 => (Access::Ask, false),
        _ => (Access::Deny, false),
    };
    (effect, access, certain)
}
