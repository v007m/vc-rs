//! A `command:` step's map form (D1149): `run` or `args`, `dir` and `env`.

use vc_diagnostics::Code;

use super::types;
use super::types::{Shape, Ty};

/// `command`: a shell line, or the map that names `run` or `args`.
pub const COMMAND: Ty = Ty::Either(&[Ty::Template, Ty::Obj(map)]);

shape! {
    /// The map form of a `command:` step.
    map = Shape::new("command", "A command: a shell line or an argument list, its folder and environment", &[
        types::key("run", Ty::Template).doc("A line for the host's shell, each value quoted as one word")
            .example("docker compose up -d --wait"),
        types::key("args", Ty::List(&Ty::Template)).doc("A program and its arguments, run with no shell")
            .example("[git, rev-parse, HEAD]"),
        types::key("dir", Ty::Template).doc("The folder it runs in, inside the project").example("services/app"),
        types::key("env", Ty::MapOf(&Ty::Template)).doc("Variables added to the process's environment")
            .example("{NODE_ENV: test}"),
    ])
    .one_of(&["run", "args"], Code::V2201)
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
