//! A `command:` step's map form (D1149): `run` or `args`, `dir`, `env` and `background`.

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
        types::key("background", Ty::Obj(background))
            .doc("Keep it running after the step, ready once `ready` holds; the test's cleanup stops it")
            .example("{ready: {port: 8080}}"),
    ])
    .one_of(&["run", "args"], Code::V2201)
}

shape! {
    /// `background:` on a command.
    background = Shape::new("background", "A command that keeps running until the test's cleanup stops it", &[
        types::key("ready", Ty::Obj(ready)).required().doc("What it waits for before the next step"),
        types::key("within", Ty::Duration).default("60s").doc("How long it may take to be ready; it stands in for `timeout`")
            .example("30s"),
    ])
}

shape! {
    /// `background.ready`: exactly one of a port, a url or a log line.
    ready = Shape::new("ready", "What a background command waits for: one of `port`, `url` or `log`", &[
        types::key("port", Ty::Either(&[Ty::Template, Ty::Int])).doc("Something listens on this localhost port").example("8080"),
        types::key("url", Ty::Template).doc("A GET of this url answers 2xx").example("http://localhost:8080/health"),
        types::key("log", Ty::Template).doc("This text shows up in its stdout or stderr").example("listening on"),
    ])
    .one_of(&["port", "url", "log"], Code::V2201)
}

#[cfg(test)]
#[path = "command_tests.rs"]
mod tests;
