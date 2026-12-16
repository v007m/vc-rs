use vc_diagnostics::{Code, Diagnostic};
use vc_model::{FileKind, SourceFileId};
use vc_parser::{Node, Syntax};

use super::{LeafTy, Walk};
use crate::shapes;
use crate::shapes::{Scope, Unit};

fn tree(text: &str) -> Node {
    vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, text).0.unwrap()
}

fn walk(kind: FileKind, text: &str) -> Walk {
    super::check(&tree(text), shapes::root(kind))
}

fn only(walk: &Walk) -> &Diagnostic {
    assert_eq!(walk.diagnostics.len(), 1, "{:?}", walk.diagnostics);
    walk.diagnostics.iter().next().unwrap()
}

#[test]
fn reports_an_unknown_key_with_a_certain_fix_for_one_close_key() {
    let walk = walk(FileKind::Api, "nmae: users\n");
    let unknown = only(&walk);
    assert_eq!(unknown.code, Code::V1004);
    assert_eq!(unknown.message, "unknown key `nmae` in an api file");
    assert_eq!(unknown.help, ["did you mean `name`?"]);
    assert_eq!(unknown.fixes[0].edits[0].new_text, "name");
}

#[test]
fn a_close_key_the_map_already_writes_is_not_offered_as_a_rename() {
    let walk = walk(FileKind::Api, "nmae: users\nname: users\n");
    let unknown = only(&walk);
    assert_eq!(unknown.code, Code::V1004);
    assert_eq!(unknown.fixes, []);
}

#[test]
fn lists_the_keys_when_nothing_is_close() {
    let walk = walk(FileKind::Load, "mix: []\nstages: []\nzzz: 1\n");
    let unknown = only(&walk);
    assert!(unknown.help[0].starts_with("expected one of `name`, `mix`"), "{:?}", unknown.help);
    assert_eq!(unknown.fixes, []);
}

#[test]
fn reports_missing_required_keys_at_the_first_key() {
    let walk = walk(FileKind::Api, "apis:\n  - path: /users\n");
    let missing = only(&walk);
    assert_eq!(missing.code, Code::V1005);
    assert_eq!(missing.message, "an api needs `id`");
    assert_eq!(missing.primary.span.start.line, 2);
    assert!(missing.help[0].starts_with("add `id: create`"));
    let config = walk_config("project: x\n");
    assert_eq!(only(&config).code, Code::V1003);
}

fn walk_config(text: &str) -> Walk {
    walk(FileKind::Config, text)
}

#[test]
fn offers_to_unquote_a_quoted_number_or_flag() {
    let walk = walk_config("syntaxVersion: '2'\n");
    let wrong = only(&walk);
    assert_eq!((wrong.code, wrong.message.as_str()), (Code::V2302, "expected an integer, found text"));
    assert_eq!(wrong.fixes[0].title, "Write `2`");
    let walk = walk_config("syntaxVersion: 2\ndefaults: {concurrency: x}\n");
    assert_eq!(only(&walk).fixes, []);
    let flag = walk_config("syntaxVersion: 2\nprofiles: [{id: dev, default: \"true\"}]\n");
    assert_eq!(only(&flag).fixes[0].edits[0].new_text, "true");
    let either = walk_config("syntaxVersion: 2\ndefaults: {retry: \"3\"}\n");
    assert_eq!(only(&either).fixes[0].title, "Write `3`");
}

#[test]
fn checks_maps_lists_and_words() {
    let not_map = walk(FileKind::Api, "apis: [x]\n");
    assert_eq!(only(&not_map).message, "expected a map of `id`, `name`, `method`, …, found text");
    let not_list = walk(FileKind::Api, "apis: {}\n");
    assert_eq!(only(&not_list).message, "`apis` takes a list: write `apis: [{id: …}]`");
    let word = walk(FileKind::Api, "apis: [{id: a, path: /, method: GTE}]\n");
    let word = only(&word);
    assert_eq!(word.message, "expected one of `GET`, `POST`, `PUT`, `PATCH`, `DELETE`, `HEAD`, `OPTIONS`, found `GTE`");
    assert_eq!(word.help, ["did you mean `GET`?"]);
}

#[test]
fn a_word_no_alternative_takes_is_named_with_every_alternative() {
    let flag = walk_config("syntaxVersion: 2\nprofiles: [{id: dev, default: true, agents: {write: maybe}}]\n");
    let flag = only(&flag);
    assert_eq!(flag.message, "expected one of `allow`, `ask`, `deny`, found `maybe`");
    assert_eq!(flag.help, ["expected one of `allow`, `ask`, `deny`"]);
    let close = walk_config("syntaxVersion: 2\nprofiles: [{id: dev, default: true, agents: {write: aks}}]\n");
    assert_eq!(only(&close).help, ["did you mean `ask`?"]);
    let retry = walk(FileKind::Api, "apis: [{id: a, path: /, http: {retry: {max: 2, on: [timeout, teapot, 503]}}}]\n");
    assert_eq!(
        only(&retry).message,
        "expected an integer or one of `connect`, `timeout`, `1xx`, `2xx`, `3xx`, `4xx`, `5xx`, found `teapot`"
    );
}

#[test]
fn needs_exactly_one_of_a_group() {
    let none = walk(FileKind::Test, "tests: [{id: getsUser}]\n");
    assert_eq!((only(&none).code, only(&none).message.as_str()), (Code::V2201, "a test needs `call` or `steps`"));
    let both = walk(FileKind::Test, "tests: [{id: getsUser, call: users#get, steps: []}]\n");
    let both = only(&both);
    assert_eq!(both.message, "write only one of `call` or `steps`");
    assert_eq!(both.secondary.len(), 1);
    assert!(both.primary.span.start.column > both.secondary[0].span.start.column);
}

#[test]
fn collects_leaves_with_their_scopes() {
    let text = "tests:\n  - id: a\n    call: users#get\n    examples: [{n: 1}]\n    expect:\n      status: 200\n      timing: {total: {lt: 1s}}\n      cel: {ok: 'true'}\n";
    let walk = walk(FileKind::Test, text);
    assert!(walk.diagnostics.is_empty(), "{:?}", walk.diagnostics);
    let kinds: Vec<_> = walk.leaves.iter().map(|leaf| leaf.ty).collect();
    assert_eq!(kinds, [LeafTy::Value, LeafTy::Status, LeafTy::Matcher(Unit::Duration), LeafTy::Cel]);
    let status = &walk.leaves[1];
    assert!(status.scope.has(Scope::CALL.with(Scope::EXAMPLES)));
    assert!(!walk.leaves[0].scope.has(Scope::EXAMPLES), "examples does not see itself");
    let tree = tree(text);
    assert_eq!(
        super::at(&tree, &status.path).and_then(Node::as_scalar).map(|scalar| scalar.text.as_str()),
        Some("200")
    );
    assert!(super::at(&tree, &[0, 0, 0, 0, 0]).is_none());
}

#[test]
fn reads_a_row_source_before_the_run_but_inline_rows_per_instance() {
    let scope = |examples: &str| {
        let text = format!("tests:\n  - id: a\n    call: users#get\n    examples: {examples}\n");
        walk(FileKind::Test, &text).leaves[0].scope
    };
    assert!(scope("'${dataset.cities | take(3)}'").has(Scope::ROWS));
    assert!(scope("{$file: rows.csv}").has(Scope::ROWS));
    assert!(!scope("[{n: 1}]").has(Scope::ROWS), "inline rows render per instance");
}

#[test]
fn records_the_ids_of_actions() {
    let text = "beforeAll:\n  - id: seed\n    command: ./seed\n  - command: ./other\n";
    assert_eq!(walk(FileKind::Test, text).steps, ["seed"]);
}

#[test]
fn takes_the_first_alternative_that_fits() {
    let walk = walk(FileKind::Api, "auth: {use: shopOauth, vars: {a: 1}}\napis: [{id: a, path: /, auth: none}]\n");
    assert!(walk.diagnostics.is_empty(), "{:?}", walk.diagnostics);
    let wrong = super::check(&tree("auth: [x]\n"), shapes::root(FileKind::Api));
    assert_eq!(only(&wrong).message, "expected a reference or a map of `use`, `vars`, found a list");
}

#[test]
fn checks_inside_the_alternative_it_takes() {
    let walk = walk(FileKind::Api, "auth: {use: shopOauth, varz: {a: 1}}\n");
    assert_eq!(only(&walk).message, "unknown key `varz` in an auth override");
    let id = walk_config("syntaxVersion: 2\nprofiles: [{id: 5}]\n");
    assert_eq!(only(&id).code, Code::V2302);
}

#[test]
fn takes_a_schema_as_a_map_or_a_file_name() {
    let body =
        |schema: &str| format!("tests:\n  - id: a\n    call: users#get\n    expect: {{body: {{schema: {schema}}}}}\n");
    assert!(walk(FileKind::Test, &body("{$file: user.json}")).diagnostics.is_empty());
    assert!(walk(FileKind::Test, &body("user.json")).diagnostics.is_empty());
    assert_eq!(only(&walk(FileKind::Test, &body("[x]"))).code, Code::V2302);
}

#[test]
fn adds_sibling_roots_only_when_the_sibling_is_written() {
    let walk = walk(FileKind::Test, "tests:\n  - id: a\n    call: users#get\n    expect: {status: 200}\n");
    assert!(!walk.leaves[0].scope.has(Scope::EXAMPLES), "{:?}", walk.leaves);
    let sizes = walk_config("syntaxVersion: 2\nhistory: {maxBodySize: 1mb}\n");
    assert_eq!(sizes.leaves.iter().map(|leaf| leaf.ty).collect::<Vec<_>>(), [LeafTy::Size]);
}

#[test]
fn a_top_level_dollar_schema_is_allowed_in_every_kind_and_ignored() {
    for kind in FileKind::ALL {
        let text = "$schema: https://example.com/x.schema.json\nnmae: 1\n";
        let walk = walk(kind, text);
        let unknown: Vec<_> = walk.diagnostics.iter().filter(|d| d.code == Code::V1004).collect();
        assert_eq!(unknown.len(), 1, "{kind:?}: only `nmae` is unknown: {unknown:?}");
        assert_eq!(unknown[0].primary.span.start.line, 2);
    }
    let nested = walk(FileKind::Api, "headers: {x: 1}\napis:\n  - id: a\n    $schema: x\n");
    assert!(nested.diagnostics.iter().any(|d| d.code == Code::V1004), "only the top level is allowed");
}

#[test]
fn unknown_key_in_a_flow_request_says_a_flow_request() {
    let text = "auth:\n  - id: login\n    type: flow\n    requests:\n      - url: http://x\n        call: y\n";
    let walk = walk(FileKind::Config, text);
    let unknown = walk.diagnostics.iter().find(|found| found.code == Code::V1004).expect("V1004");
    assert_eq!(unknown.message, "unknown key `call` in a flow request");
}

#[test]
fn test_defaults_timeout_has_help_line() {
    let text = "tests:\n  - id: a\n    steps: [{call: users#get}]\n    defaults: {timeout: 5s}\n";
    let walk = walk(FileKind::Test, text);
    let unknown = walk.diagnostics.iter().find(|found| found.code == Code::V1004).expect("V1004");
    assert_eq!(unknown.message, "unknown key `timeout` in a test's `defaults`");
    assert!(
        unknown.help.iter().any(|help| help.contains("`timeout` and `retry` go on the test")),
        "{:?}",
        unknown.help
    );
}

#[test]
fn unknown_key_in_body_expect_names_expect_body_and_match() {
    let text = "apis:\n  - id: a\n    path: /\n    expect: {body: {email: a@example.com}}\n";
    let walk = walk(FileKind::Api, text);
    let unknown = walk.diagnostics.iter().find(|found| found.code == Code::V1004).expect("V1004");
    assert_eq!(unknown.message, "unknown key `email` in `expect.body`");
    assert!(unknown.help.iter().any(|help| help.contains("paths go under `match:`")), "{:?}", unknown.help);
}

#[test]
fn a_key_of_a_map_one_level_down_says_where_it_goes() {
    let text = "apis:\n  - id: a\n    path: /\n    expect: {match: {id: 1}}\n";
    let walk = walk(FileKind::Api, text);
    let unknown = walk.diagnostics.iter().find(|found| found.code == Code::V1004).expect("V1004");
    assert_eq!(unknown.help, ["`match` belongs under `body`: write `body: {match: …}`"]);
}

#[test]
fn cleanup_on_a_test_with_call_has_the_step_help() {
    let text = "tests:\n  - id: keepsUser\n    call: sample#createUser\n    cleanup: false\n";
    let walk = walk(FileKind::Test, text);
    let unknown = walk.diagnostics.iter().find(|found| found.code == Code::V1004).expect("V1004");
    assert!(
        unknown.help.iter().any(|help| help.contains("write the call as a step to keep what it made")),
        "{:?}",
        unknown.help
    );
}

#[test]
fn missing_key_in_think_time_uses_its_noun() {
    let text = "mix: [{test: a.b, weight: 1}]\nstages: [{users: 1, duration: 1s}]\nthinkTime: {max: 1s}\n";
    let walk = walk(FileKind::Load, text);
    let missing = walk.diagnostics.iter().find(|found| found.code == Code::V1005).expect("V1005");
    assert_eq!(missing.message, "`thinkTime` needs `min`");
}

#[test]
fn v2302_names_every_alternative_with_one_article() {
    let retry = walk(FileKind::Api, "apis: [{id: a, path: /, http: {retry: {max: 2, on: [{a: 1}]}}}]\n");
    assert_eq!(
        only(&retry).message,
        "expected an integer or one of connect, timeout, 1xx, 2xx, 3xx, 4xx, 5xx, found a map"
    );
}

#[test]
fn a_key_that_is_the_only_one_known_is_named_alone() {
    let grpc = walk_config("syntaxVersion: 2\ngrpc: {protoRoot: x}\n");
    assert_eq!(only(&grpc).help, ["did you mean `protoRoots`?"].map(str::to_owned));
    let none = walk_config("syntaxVersion: 2\ngrpc: {zzzzzzzzzzzz: x}\n");
    assert_eq!(only(&none).help, ["expected `protoRoots`".to_owned()]);
}

#[test]
fn v2302_says_what_to_write_for_a_map_or_a_list() {
    let save = walk(FileKind::Api, "apis: [{id: a, path: /, save: [userId]}]\n");
    assert_eq!(only(&save).message, "`save` takes a map: write `save: {name: …}`");
    let expect = walk(FileKind::Test, "tests: [{id: getsUser, call: users#getUser, expect: 200}]\n");
    assert_eq!(only(&expect).message, "`expect` takes a map: write `expect: {status: 200}`");
    let notify = walk_config("syntaxVersion: 2\nalerts: [{notify: {slack: {url: x}}}]\n");
    assert_eq!(only(&notify).message, "`notify` takes a list: write `notify: [{slack: …}]`");
}

/// An api file of a type a plugin adds (D1163): the file's block and an api's own, each named
/// after the type.
const PLUGIN_FILE: &str = "\
type: kv
kv: {namespace: users}
apis:
  - id: getUser
    kv: {op: get, key: '${var.userId}'}
  - id: health
    type: http
    path: /health
";

#[test]
fn a_type_a_plugin_may_add_passes_with_its_block_on_the_file_and_on_an_api() {
    let found = walk(FileKind::Api, PLUGIN_FILE);
    assert_eq!(found.diagnostics.len(), 0, "{:?}", found.diagnostics);
    let blocks: Vec<_> = found.leaves.iter().filter(|leaf| leaf.ty == LeafTy::Value).map(|leaf| &leaf.path).collect();
    assert_eq!(blocks, [&vec![1], &vec![2, 0, 1]], "each block is a value the next stage compiles");
    let own = walk(FileKind::Api, "apis:\n  - id: put\n    type: kvstore\n    kvstore: {op: put}\n");
    assert_eq!(own.diagnostics.len(), 0, "{:?}", own.diagnostics);
}

#[test]
fn only_the_block_of_the_type_in_force_passes_and_a_type_that_is_no_word_does_not() {
    let other = walk(FileKind::Api, &PLUGIN_FILE.replace("kv: {namespace", "cache: {namespace"));
    assert_eq!((only(&other).code, only(&other).message.as_str()), (Code::V1004, "unknown key `cache` in an api file"));
    let http = walk(FileKind::Api, &PLUGIN_FILE.replace("    path: /health\n", "    path: /health\n    kv: {}\n"));
    assert_eq!(only(&http).code, Code::V1004, "an `http` api in a `kv` file has no `kv` block");
    let built_in = walk(FileKind::Api, "type: grpc\nhttp: {}\napis: []\n");
    assert_eq!(only(&built_in).code, Code::V1004, "a built-in type's block is no plugin's");
    let wrong = walk(FileKind::Api, "type: KeyValue\napis: []\n");
    assert_eq!(only(&wrong).code, Code::V2302);
    assert!(only(&wrong).message.starts_with("expected one of `http`, `graphql`"), "{}", only(&wrong).message);
}
