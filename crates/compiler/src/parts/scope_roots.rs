//! The roots each scope of a spot adds (D125), and the narrower sets a row source and a
//! run-start setting read (D350).

use vc_model::Namespace;
use vc_template::{ROW_HELP, ROW_ROOTS, Roots};

use crate::shapes::Scope;

/// Adds a scope's roots.
type AddRoots = fn(Roots) -> Roots;

/// The roots a scope adds (D125).
const SCOPE_ROOTS: &[(Scope, AddRoots)] = &[
    (Scope::CALL, Roots::with_call),
    (Scope::EXAMPLES, Roots::with_examples),
    (Scope::LOOP, Roots::in_loop),
    (Scope::FOR_EACH, Roots::in_for_each),
    (Scope::FIELD, Roots::in_redact_rule),
    (Scope::PROMPT, Roots::with_prompt),
    (Scope::TOOL, Roots::in_tool),
];

/// The roots a setting rendered once when the run starts reads (D350).
pub const RUN_START_ROOTS: &[Namespace] = &[Namespace::Var, Namespace::Secret, Namespace::Env];

/// Why a run-start setting reads only [`RUN_START_ROOTS`].
const RUN_START_HELP: &str = "`http.tls` is read once when the run starts, so it reads only `var`, `secret` and `env`";

/// The roots a spot's templates read; a row source reads only [`ROW_ROOTS`], since the engine
/// renders it before the run starts, when nothing else has a value, and `http.tls` only
/// [`RUN_START_ROOTS`]. A `command:` step's results read `command` for `response` (D1149).
pub fn roots(scope: Scope) -> Roots {
    let command = scope.has(Scope::CALL.with(Scope::COMMAND));
    let start = if command { Roots::new().with_command() } else { Roots::new() };
    let scope = if command { scope.without(Scope::CALL) } else { scope };
    let roots = SCOPE_ROOTS.iter().filter(|(added, _)| scope.has(*added)).fold(start, |roots, (_, add)| add(roots));
    if scope.has(Scope::ROWS) {
        return roots.only(ROW_ROOTS, ROW_HELP);
    }
    if scope.has(Scope::RUN_START) { roots.only(RUN_START_ROOTS, RUN_START_HELP) } else { roots }
}
