//! The `command:` step's string and map forms against the shape check.

use vc_diagnostics::Code;
use vc_model::{FileKind, SourceFileId};
use vc_parser::Syntax;

use crate::shape_check;
use crate::shapes;

fn codes(step: &str) -> Vec<Code> {
    let text = format!("tests:\n  - id: runsIt\n    steps:\n      - {step}\n");
    let tree = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, &text).0.unwrap();
    shape_check::check(&tree, shapes::root(FileKind::Test)).diagnostics.iter().map(|found| found.code).collect()
}

#[test]
fn the_string_form_stays_valid() {
    assert_eq!(codes("command: docker compose up -d --wait"), []);
}

#[test]
fn the_map_form_takes_run_or_args_with_dir_and_env() {
    assert_eq!(codes("command: {run: 'make seed', dir: services/app, env: {NODE_ENV: test}}"), []);
    assert_eq!(codes("command: {args: [git, rev-parse, '${var.ref}'], dir: '${var.where}'}"), []);
}

#[test]
fn run_and_args_together_or_neither_is_v2201() {
    assert_eq!(codes("command: {run: ls, args: [ls]}"), [Code::V2201]);
    assert_eq!(codes("command: {dir: sub}"), [Code::V2201]);
}

#[test]
fn an_unknown_key_in_the_map_is_v1004() {
    assert_eq!(codes("command: {run: ls, detach: true}"), [Code::V1004]);
}

#[test]
fn background_takes_one_ready_kind_and_within() {
    assert_eq!(codes("command: {run: ./serve, background: {ready: {port: 8080}}}"), []);
    assert_eq!(codes("command: {run: ./serve, background: {ready: {url: '${var.baseUrl}/health'}, within: 5s}}"), []);
    assert_eq!(codes("command: {args: [./serve], background: {ready: {log: listening}}}"), []);
}

#[test]
fn background_needs_exactly_one_known_ready_kind() {
    assert_eq!(codes("command: {run: ./serve, background: {ready: {port: 1, log: up}}}"), [Code::V2201]);
    assert_eq!(codes("command: {run: ./serve, background: {ready: {}}}"), [Code::V2201]);
    assert!(codes("command: {run: ./serve, background: {ready: {socket: x}}}").contains(&Code::V1004));
    assert!(codes("command: {run: ./serve, background: {within: 5s}}").contains(&Code::V1005));
    assert_eq!(codes("command: {run: ./serve, background: true}"), [Code::V2302]);
}

#[test]
fn args_is_a_list_and_env_a_map() {
    assert_eq!(codes("command: {args: ls}"), [Code::V2302]);
    assert_eq!(codes("command: {run: ls, env: [A]}"), [Code::V2302]);
}
