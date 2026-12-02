//! V4017: a name an earlier action saved is also one of the called api's own `vars`, so the
//! call reads the saved value in place of the api's default (D872).

use vc_diagnostics::{Code, Diagnostic};
use vc_parser::Node;

use super::layer::{Origin, Scope};

/// One V4017 for each default of `api` that `call` does not set itself and an earlier save in
/// `scope` has already set.
pub fn check(call: &Node, api: &Node, scope: &Scope<'_>) -> Vec<Diagnostic> {
    let Some(at) = call.get("call") else { return Vec::new() };
    let own = call.get("vars");
    let defaults = api.get("vars").map(Node::entries).unwrap_or_default();
    let shadowed = defaults
        .iter()
        .filter(|entry| own.is_none_or(|own| own.get(&entry.key).is_none()))
        .filter(|entry| matches!(scope.origin(&entry.key, (0, "")), Origin::Saved));
    shadowed.map(|entry| diagnostic(at, &entry.key)).collect()
}

fn diagnostic(at: &Node, name: &str) -> Diagnostic {
    let message = format!("`{name}` was saved earlier, so this call reads it in place of the api's default");
    let found = Diagnostic::new(Code::V4017, at.span, message).label("the api sets a default for it");
    found.help(format!("rename the save, or set `{name}` in this call's `vars` to use the api's own default"))
}
