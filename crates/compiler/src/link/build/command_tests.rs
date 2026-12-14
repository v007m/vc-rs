//! A `command:` step built into its [`CommandStep`] (D1149): the string form is `run` alone, the
//! map keeps `args`, `dir` and `env` as templates.

use vc_model::{ActionKind, CommandLine, CommandStep, Program};

use crate::testing::feed;

const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: get\n    path: /users/1\n";

/// The command of the one step of the one test, written as `step`.
fn step(step: &str) -> CommandStep {
    let compiled = feed(APIS, &format!("tests:\n  - id: runsIt\n    steps:\n      - command: {step}\n"));
    assert!(!compiled.diagnostics.has_errors(), "{:?}", compiled.diagnostics);
    let program: &Program = compiled.program.as_ref().unwrap();
    let found = program.actions.iter().find_map(|action| match &action.kind {
        ActionKind::Command(command) => Some(command.as_ref().clone()),
        _ => None,
    });
    found.unwrap()
}

fn literal(line: &CommandLine) -> Vec<&str> {
    match line {
        CommandLine::Shell(run) => vec![run.as_literal().unwrap()],
        CommandLine::Argv(args) => args.iter().map(|arg| arg.as_literal().unwrap()).collect(),
    }
}

#[test]
fn the_string_form_is_run_alone() {
    let built = step("make seed");
    assert_eq!(literal(&built.line), ["make seed"]);
    assert!(built.dir.is_none() && built.env.is_empty());
}

#[test]
fn the_map_form_keeps_run_dir_and_env() {
    let built = step("{run: 'make seed', dir: services/app, env: {NODE_ENV: test, WHO: '${var.apiUrl}'}}");
    assert!(matches!(built.line, CommandLine::Shell(_)));
    assert_eq!(literal(&built.line), ["make seed"]);
    assert_eq!(built.dir.as_ref().and_then(|dir| dir.as_literal()), Some("services/app"));
    assert_eq!(built.env["NODE_ENV"].as_literal(), Some("test"));
    assert_eq!(built.env["WHO"].references().count(), 1);
}

#[test]
fn args_are_one_template_each() {
    let built = step("{args: [git, rev-parse, 'HEAD~1']}");
    assert!(matches!(built.line, CommandLine::Argv(_)));
    assert_eq!(literal(&built.line), ["git", "rev-parse", "HEAD~1"]);
    let templated = step("{args: [echo, '${var.apiUrl}'], dir: '${var.apiUrl}'}");
    let CommandLine::Argv(args) = &templated.line else { panic!("args") };
    assert_eq!(args[1].references().count(), 1);
    assert_eq!(templated.dir.unwrap().references().count(), 1);
}
