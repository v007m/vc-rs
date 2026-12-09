//! The renamed `expect` and `source` keys (D855, D860, D886) and the `$.` body paths (V4016):
//! `vc check` reads each old spelling as the new one and warns, and `vc check --fix` writes the new.

use crate::{Project, checks_clean, said};

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n",
);

/// An api file synced from a spec with `only`, and a `size` in flow and in block form.
const USERS: (&str, &str) = (
    "services/users/users.api.yaml",
    concat!(
        "baseUrl: ${var.baseUrl}\nsource:\n  openapi: /specs/users.yaml\n  only: [listUsers]\napis:\n",
        "  - id: list\n    path: /users\n    operationId: listUsers\n    expect:\n      status: 200\n",
        "      size: {$lt: 1mb}\n",
        "  - id: get\n    path: /users/1\n    expect:\n      status: 200\n      size:\n        $lt: 2kb\n",
    ),
);

const SPEC: (&str, &str) = ("specs/users.yaml", "openapi: 3.1.0\ninfo: {title: users, version: '1'}\npaths: {}\n");

/// A `graphql` api that writes `errors: none`, and a test that writes `errors: any` and `$.id`.
const GRAPH: (&str, &str) = (
    "services/graph/graph.api.yaml",
    concat!(
        "type: graphql\nbaseUrl: ${var.baseUrl}\napis:\n  - id: me\n    body:\n      query: 'query Me { me { id } }'\n",
        "    expect:\n      errors: none\n",
    ),
);

const TESTS: (&str, &str) = (
    "services/graph/me.test.yaml",
    concat!(
        "tests:\n  - id: readsMe\n    call: graph#me\n    expect:\n      errors: any\n      body:\n        match:\n",
        "          $.id: 1\n          $: {$type: object}\n",
    ),
);

fn project() -> Project {
    Project::new(&[CONFIG, USERS, SPEC, GRAPH, TESTS])
}

#[test]
fn the_old_expect_spellings_are_errors_and_check_fails() {
    let output = project().vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(2), "an old spelling is an error\n{shown}");
    for old in
        ["`size` moved to `body.size`", "`only` is now `operations`", "`errors: any` is now `errors: {$empty: false}`"]
    {
        assert!(shown.contains(old), "{old}\n{shown}");
    }
    assert!(!shown.contains("V4016"), "the lints wait for the errors to be fixed\n{shown}");
    let fixed = project();
    let output = fixed.vc(&["check", "--fix", "--yes"]).output().unwrap();
    let shown = said(&output);
    assert!(shown.contains("`$.id` starts with `$`") || shown.contains("-          $.id: 1"), "{shown}");
    assert!(!fixed.read(TESTS.0).contains("$.id"), "V4016 is fixed in a later pass of the same run");
    assert_eq!(output.status.code(), Some(0), "{shown}");
}

#[test]
fn fix_writes_the_new_spellings_and_the_project_checks_clean() {
    let project = project();
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let users = project.read(USERS.0);
    assert!(users.contains("operations: [listUsers]") && !users.contains("only:"), "{users}");
    assert!(!users.contains("\n      size:"), "both `size` keys left `expect`\n{users}");
    assert!(users.contains("      body:\n        size:\n          $lt: 2kb\n"), "a block value moves whole\n{users}");
    let graph = project.read(GRAPH.0);
    assert!(graph.contains("errors: []") && !graph.contains("none"), "{graph}");
    let tests = project.read(TESTS.0);
    assert!(tests.contains("errors: {$empty: false}") && !tests.contains("$.id") && tests.contains("          id: 1"));
    checks_clean(&project);
}
