//! Keys of a test or an action that cannot go together or do not fit its kind: `repeat` with
//! `forEach` (V2214, D863), `saves` on an action that is not a `function` or a `test` (V1004, D868),
//! and the request keys of a `test:` action, which runs the reused test as written (V2213, D270, D851).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::Node;

use super::project;
use super::project::Project;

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
            diagnostics.extend(reused_with_request(node));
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

/// V1004 at the `saves` of an action that runs neither a function nor a test.
fn misplaced_saves(node: &Node) -> Option<Diagnostic> {
    let saves = node.entry("saves")?;
    if node.get("function").is_some() || node.get("test").is_some() {
        return None;
    }
    let message = "`saves` is not a key of a `call` or `command` action";
    Some(
        Diagnostic::new(Code::V1004, saves.key_span, message)
            .label("not a known key here")
            .help("`saves` names what a `function` or `test` action saves; a `call` saves with `save`"),
    )
}

/// The request keys a `test:` action would ignore: the reused test sends what it wrote.
const REQUEST_KEYS: [&str; 7] = ["headers", "expect", "auth", "query", "body", "poll", "exchange"];

/// V2213 at each request key of a `test:` action. They are not read, and dropping them could not
/// change what runs, but where they belong (the reused test, or a step of this one) is the
/// author's to say, so there is no fix.
fn reused_with_request(node: &Node) -> Vec<Diagnostic> {
    if node.get("test").is_none() {
        return Vec::new();
    }
    let strays = REQUEST_KEYS.iter().filter_map(|key| node.entry(key));
    strays
        .map(|entry| {
            let message = format!("`{}` does not apply to a `test:` action", entry.key);
            Diagnostic::new(Code::V2213, entry.key_span, message)
                .label("a `test:` action runs the reused test as written")
                .help("set it in the reused test, or on a step of this test")
        })
        .collect()
}

#[cfg(test)]
#[path = "action_keys_tests.rs"]
mod tests;
