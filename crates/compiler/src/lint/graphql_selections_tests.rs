use vc_diagnostics::{Code, Diagnostic};

use crate::testing::{file, spots};
use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

const APIS: &str = "\
type: graphql
baseUrl: ${var.baseUrl}
apis:
  - id: getUser
    graphql:
      document: |
        query GetUser { user(id: 1) { id name friends { id } ...Contact } }
        fragment Contact on User { email }
  - id: open
    graphql:
      document: '{ user(id: 1) { id ...Elsewhere } settings }'
";

fn compile(apis: &str, tests: &str) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", apis),
        file("services/users/crud.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

/// The V3209 diagnostics of `compiled`.
fn unselected(compiled: &Compiled) -> Vec<&Diagnostic> {
    compiled.diagnostics.iter().filter(|found| found.code == Code::V3209).collect()
}

#[test]
fn a_test_that_checks_a_field_the_document_does_not_select_is_v3209() {
    let tests = "\
tests:
  - id: readsAUser
    call: users#getUser
    expect:
      body:
        match:
          data.user.id: 1
          data.user.nmae: Ada
          data.user.email: {$type: string}
          data.user.friends[0].id: 2
          data.user.friends.0.role: admin
";
    let compiled = compile(APIS, tests);
    let found: Vec<_> = spots(&compiled).into_iter().filter(|(code, ..)| *code == Code::V3209).collect();
    assert_eq!(found, [(Code::V3209, 8, 11, 14), (Code::V3209, 11, 11, 24)]);
    let found = unselected(&compiled);
    assert_eq!(found[0].message, "the document does not select `nmae` under `data.user`");
    assert_eq!(
        found[0].help,
        ["did you mean `name`? the operation `GetUser` selects `email`, `friends`, `id`, `name` there"]
    );
    assert_eq!(found[1].message, "the document does not select `role` under `data.user.friends.0`");
    assert_eq!(
        found[1].help,
        ["the operation `GetUser` selects `id` there; add `role` to the document, or fix the path"]
    );
    assert!(found[0].secondary.iter().any(|label| label.text == "the operation"), "{:?}", found[0].secondary);
}

#[test]
fn steps_actions_polls_and_the_api_s_own_expect_are_checked_too() {
    let apis = APIS.replace(
        "  - id: open\n",
        "    expect:\n      body:\n        match:\n          data.users: []\n  - id: open\n",
    );
    let tests = "\
beforeAll:
  - call: users#getUser
    expect: {body: {match: {data.me: 1}}}
tests:
  - id: readsInSteps
    steps:
      - call: users#getUser
        poll:
          every: 1s
          timeout: 10s
          until: {body: {match: {data.user.age: 3}}}
";
    let compiled = compile(&apis, tests);
    assert!(!compiled.diagnostics.has_errors(), "{:?}", compiled.diagnostics);
    let found: Vec<&str> = unselected(&compiled).iter().map(|found| found.message.as_str()).collect();
    assert_eq!(
        found,
        [
            "the document does not select `users` under `data`",
            "the document does not select `me` under `data`",
            "the document does not select `age` under `data.user`",
        ]
    );
}

#[test]
fn an_open_level_another_root_or_a_path_that_is_no_field_name_is_not_checked() {
    let tests = "\
tests:
  - id: readsWhatItMay
    call: users#open
    expect:
      body:
        match:
          data.user.anything: 1
          data.settings.theme: dark
          errors[0].message: boom
          data.user[\"not a name\"]: 1
          data: {$type: object}
";
    assert_eq!(unselected(&compile(APIS, tests)), Vec::<&Diagnostic>::new());
}

#[test]
fn a_selected_path_and_an_http_api_are_clean() {
    let tests = "\
tests:
  - id: readsAUser
    call: users#getUser
    expect: {body: {match: {data.user.name: Ada, data.user.friends[*].id: 2, $.data.user.email: x}}}
  - id: readsRest
    call: rest#get
    expect: {body: {match: {data.nothing: 1}}}
";
    let rest = file("services/rest/rest.api.yaml", "baseUrl: ${var.baseUrl}\napis:\n  - id: get\n    path: /x\n");
    let mut files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", APIS),
        file("services/users/crud.test.yaml", tests),
    ];
    files.push(rest);
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    assert_eq!(unselected(&compiled), Vec::<&Diagnostic>::new(), "{:?}", compiled.diagnostics);
}

#[test]
fn a_check_that_passes_on_a_missing_field_is_not_v3209() {
    let tests = "\
tests:
  - id: keepsTheNoteHidden
    call: users#getUser
    expect:
      body:
        match:
          data.user.secretNote: {$exists: false}
          data.user.token: {$not: {$exists: true}}
          data.user.ssn: {$anyOf: [{$exists: false}, {$eq: hidden}]}
          data.user.pin: {$allOf: [{$not: {$type: string}}, {$not: {$eq: 1}}]}
          data.user.role: {$not: {$exists: false}}
          data.user.age: {$exists: true}
          data.user.plan: {$not: {$not: {$eq: pro}}}
          data.user.tier: {$anyOf: [{$eq: 1}, {$type: number}]}
          data.user.nick: null
";
    let found: Vec<String> = unselected(&compile(APIS, tests)).iter().map(|found| found.message.clone()).collect();
    let keys = ["role", "age", "plan", "tier", "nick"];
    let expected: Vec<String> =
        keys.iter().map(|key| format!("the document does not select `{key}` under `data.user`")).collect();
    assert_eq!(found, expected);
}
