//! Keys of a test or an action that cannot go together or do not fit its kind: `repeat` with
//! `forEach` (V2214, D863), `saves` on an action that is not a `script` or a `test` (V1004, D868),
//! and the keys that do not apply to a `command:`, `script:` or `test:` action, or to a `command:`
//! action's `expect` (V2213, D270, D851, D937, D1149).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::Node;

use super::project;
use super::project::Project;
use crate::shapes;

/// Reports the keys that exclude each other, and the `saves` that name nothing.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        let tests = project::list(source.root, "tests").iter();
        for node in project::actions(source).into_iter().chain(tests) {
            diagnostics.extend(both(node));
        }
        for node in project::actions(source) {
            diagnostics.extend(misplaced_saves(node));
            diagnostics.extend(refused(node));
            diagnostics.extend(command_checks(node));
        }
    }
    diagnostics
}

/// V2214 at the `forEach` of a node that also has `repeat`.
fn both(node: &Node) -> Option<Diagnostic> {
    let each = node.entry("forEach")?;
    node.get("repeat")?;
    Some(
        Diagnostic::new(Code::V2214, each.key_span, "`repeat` and `forEach` exclude each other")
            .label("only one of them can apply")
            .help("keep `repeat` to run a fixed number of times, or `forEach` to run once per row"),
    )
}

/// V1004 at the `saves` of an action that runs neither a script nor a test.
fn misplaced_saves(node: &Node) -> Option<Diagnostic> {
    let saves = node.entry("saves")?;
    if ["script", "test", "command"].iter().any(|kind| node.get(kind).is_some()) {
        return None;
    }
    let message = "`saves` is not a key of a `call` or `command` action";
    Some(
        Diagnostic::new(Code::V1004, saves.key_span, message)
            .label("not a known key here")
            .help("`saves` names what a `script` or `test` action saves; a `call` saves with `save`"),
    )
}

/// The keys of a request, which only a call sends.
const REQUEST_KEYS: [&str; 7] = ["headers", "expect", "auth", "query", "body", "poll", "exchange"];

/// One kind of action and the keys that do not apply to it: the executor never reads them.
struct Refused {
    /// The key that makes the action this kind.
    kind: &'static str,
    /// What the action does, for the label.
    does: &'static str,
    keys: &'static [&'static str],
}

/// The keys each kind of action ignores (D937). `retry` is read for every kind, so it is on none
/// of them; `cache` is read only for a `call` or `test`.
const REFUSED: [Refused; 3] = [
    Refused {
        kind: "command",
        does: "a `command:` action runs a shell line and sends no request",
        keys: &["headers", "auth", "query", "body", "poll", "exchange", "saves", "cleanup", "cache"],
    },
    Refused {
        kind: "script",
        does: "a `script:` action calls a hook and sends no request",
        keys: &["headers", "expect", "auth", "query", "body", "poll", "exchange", "save", "cleanup", "cache"],
    },
    Refused {
        kind: "test",
        does: "a `test:` action runs the reused test as written",
        keys: &["headers", "expect", "auth", "query", "body", "poll", "exchange", "save"],
    },
];

/// V2213 at each key of `node` that does not apply to its kind. They are not read, and dropping
/// them could not change what runs, but where they belong (the reused test, or a step of this
/// one) is the author's to say, so there is no fix.
fn refused(node: &Node) -> Vec<Diagnostic> {
    let Some(refused) = REFUSED.iter().find(|refused| node.get(refused.kind).is_some()) else {
        return Vec::new();
    };
    let strays = refused.keys.iter().filter_map(|key| node.entry(key));
    strays
        .map(|entry| {
            let message = format!("`{}` does not apply to a `{}:` action", entry.key, refused.kind);
            Diagnostic::new(Code::V2213, entry.key_span, message).label(refused.does).help(help(refused, &entry.key))
        })
        .collect()
}

/// The `expect` keys a `command:` action reads: its result's, and `cel` over them (D1149).
const COMMAND_CHECKS: [&str; 4] = ["exitCode", "stdout", "stderr", "cel"];

/// V2213 at each check in a `command:` action's `expect` that reads a response, which a command
/// does not have. A key the shape does not know is the shape check's error.
fn command_checks(node: &Node) -> Vec<Diagnostic> {
    let Some(expect) = node.get("command").and_then(|_| node.get("expect")) else { return Vec::new() };
    let known = |key: &str| shapes::expect().all_keys().any(|known| known.name == key);
    let strays =
        expect.entries().iter().filter(|entry| known(&entry.key) && !COMMAND_CHECKS.contains(&entry.key.as_str()));
    strays
        .map(|entry| {
            let message = format!("`expect.{}` does not apply to a `command:` action", entry.key);
            Diagnostic::new(Code::V2213, entry.key_span, message)
                .label("a command has no response")
                .help("a `command:` action checks `exitCode`, `stdout`, `stderr` and `cel`")
        })
        .collect()
}

/// Where a key that does not apply belongs.
fn help(refused: &Refused, key: &str) -> &'static str {
    match (refused.kind, key) {
        ("test", "save") => "a `test:` action declares what it saves with `saves:`",
        ("test", _) => "set it in the reused test, or on a step of this test",
        _ if REQUEST_KEYS.contains(&key) => "only a `call` step sends a request; remove it",
        _ => "an action of this kind does not read it; remove it",
    }
}

#[cfg(test)]
#[path = "action_keys_tests.rs"]
mod tests;
