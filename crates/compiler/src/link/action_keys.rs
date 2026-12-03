//! Keys of a test or an action that cannot go together or do not fit its kind: `repeat` with
//! `forEach` (V2214, D863), and `saves` on an action that is not a `function` or a `test` (V1004, D868).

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
