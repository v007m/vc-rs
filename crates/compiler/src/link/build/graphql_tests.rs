use vc_diagnostics::{Code, Diagnostic};
use vc_model::{
    Api, BodySpec, CheckKind, ContentHash, GraphqlBody, Matcher, MatcherArg, Method, Part, Program, Protocol,
    SourceFile, SourcePath, TemplateValue,
};

use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

/// A `graphql` file: its own `graphql.path`, an api that sets its own `path`, and an `http` one.
const APIS: &str = "\
baseUrl: ${var.apiUrl}
type: graphql
graphql:
  path: /api/graphql
apis:
  - id: getUser
    graphql:
      document: 'query GetUser($id: ID!, $limit: Int) { user(id: $id) { id name } }'
      variables: {id: '${var.userId}', limit: 2}
      operationName: GetUser
  - id: admin
    path: /admin/graphql
    graphql:
      document: 'query Admin { me { id } }'
  - id: health
    type: http
    path: /health
";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// Tests that call the graphql apis, so the linker checks their templates from a call.
const TESTS: &str = "tests:\n  - id: getsUser\n    call: users#getUser\n  - id: getsMe\n    call: users#admin\n";

fn compile(apis: &str, config: &str) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/users/users.api.yaml", apis),
        file("services/users/crud.test.yaml", TESTS),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

fn compiled(apis: &str) -> std::sync::Arc<Program> {
    let compiled = compile(apis, &format!("{CONFIG}    vars: {{userId: u1}}\n"));
    assert_eq!(compiled.diagnostics.iter().count(), 0, "{:?}", compiled.diagnostics);
    compiled.program.unwrap()
}

fn api<'p>(program: &'p Program, id: &str) -> &'p Api {
    program.apis.values().find(|api| program.str(api.id.sym()) == Some(&format!("users#{id}"))).unwrap()
}

fn path(api: &Api) -> &str {
    let [Part::Literal(path)] = api.path.parts.as_slice() else { panic!("{:?}", api.path) };
    path
}

fn body(api: &Api) -> &GraphqlBody {
    let BodySpec::Graphql(body) = &api.body else { panic!("{:?}", api.body) };
    body
}

#[test]
fn a_graphql_api_posts_its_query_variables_and_operation_name() {
    let program = compiled(APIS);
    let get = api(&program, "getUser");
    assert_eq!((get.protocol, get.method), (Protocol::Graphql, Method::Post));
    let body = body(get);
    assert_eq!(body.document, "query GetUser($id: ID!, $limit: Int) { user(id: $id) { id name } }");
    assert_eq!(body.operation_name.as_deref(), Some("GetUser"));
}

#[test]
fn the_variables_are_templates_and_values_of_their_own_type() {
    let program = compiled(APIS);
    let body = body(api(&program, "getUser"));
    let TemplateValue::Map(variables) = &body.variables else { panic!("{:?}", body.variables) };
    assert_eq!(variables.keys().collect::<Vec<_>>(), ["id", "limit"]);
    assert!(matches!(&variables["id"], TemplateValue::String(id) if id.single_ref().is_some()), "{variables:?}");
    assert!(matches!(&variables["limit"], TemplateValue::Number(limit) if limit.as_u64() == Some(2)));
}

#[test]
fn unset_variables_are_an_empty_map_and_an_unset_operation_name_is_none() {
    let program = compiled(APIS);
    let body = body(api(&program, "admin"));
    assert_eq!(body.variables, TemplateValue::Map(indexmap::IndexMap::new()));
    assert_eq!(body.operation_name, None);
}

#[test]
fn the_path_is_the_apis_own_else_the_files_graphql_path_else_slash_graphql() {
    let program = compiled(APIS);
    assert_eq!((path(api(&program, "getUser")), path(api(&program, "admin"))), ("/api/graphql", "/admin/graphql"));
    let bare = APIS.replace("graphql:\n  path: /api/graphql\n", "");
    assert_eq!(path(api(&compiled(&bare), "getUser")), "/graphql");
}

#[test]
fn an_http_api_in_a_graphql_file_stays_http() {
    let program = compiled(APIS);
    let health = api(&program, "health");
    assert_eq!((health.protocol, health.method, path(health)), (Protocol::Http, Method::Get, "/health"));
    assert_eq!(health.body, BodySpec::None);
}

#[test]
fn the_query_is_a_document_so_a_dollar_brace_in_it_is_kept_and_never_checked() {
    let query = "'query Search { search(text: \"${x} and ${var.nope}\") { id } }'";
    let apis = APIS.replace("'query Admin { me { id } }'", query);
    let program = compiled(&apis);
    assert_eq!(body(api(&program, "admin")).document, "query Search { search(text: \"${x} and ${var.nope}\") { id } }");
}

#[test]
fn an_unset_var_in_variables_is_v2101() {
    let compiled = compile(APIS, CONFIG);
    let unset: Vec<&Diagnostic> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2101).collect();
    let [unset] = unset.as_slice() else { panic!("{:?}", compiled.diagnostics) };
    assert_eq!(&APIS[unset.primary.span.start.offset..unset.primary.span.end.offset], "${var.userId}");
}

#[test]
fn errors_an_empty_list_or_not_empty_is_an_errors_check_and_the_old_words_are_a_v1019_error_with_a_fix() {
    let read = |program: &Program| {
        let [check] = api(program, "getUser").expect.checks.as_slice() else { panic!("one check") };
        assert_eq!((check.kind, check.target.as_ref()), (CheckKind::Errors, None));
        let Matcher::All(calls) = &check.matcher else { panic!("{:?}", check.matcher) };
        (calls[0].name.clone(), calls[0].arg.clone())
    };
    let none = ("entries".to_owned(), MatcherArg::Matchers(Vec::new()));
    let any = ("empty".to_owned(), MatcherArg::Value(TemplateValue::Bool(false)));
    for (word, written, expected) in [("none", "[]", none), ("any", "{$empty: false}", any)] {
        assert_eq!(read(&compiled(&with_errors_apis(written))), expected, "{written}");
        let apis = with_errors_apis(word);
        let old = compile(&apis, &format!("{CONFIG}    vars: {{userId: u1}}\n"));
        assert_eq!(codes(&old).iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V1019], "{word}");
        assert!(old.diagnostics.has_errors() && old.program.is_none(), "{word} is an error now");
        assert_eq!(read(&compiled(&fixed(&apis, &old))), expected, "{word} is fixed to {written}");
    }
}

#[test]
fn an_apis_effect_compiles_into_the_program_and_another_word_is_not_one() {
    let apis = APIS
        .replace("  - id: admin\n", "  - id: admin\n    effect: change\n")
        .replace("  - id: health\n    type: http\n", "  - id: health\n    type: http\n    effect: delete\n")
        .replace("  - id: getUser\n", "  - id: getUser\n    effect: read\n");
    let program = compiled(&apis);
    let effect = |id: &str| api(&program, id).effect;
    assert_eq!(
        (effect("getUser"), effect("admin"), effect("health")),
        (Some(vc_model::Effect::Read), Some(vc_model::Effect::Change), Some(vc_model::Effect::Delete))
    );
    assert_eq!(api(&compiled(APIS), "getUser").effect, None, "left to be derived from the method or operation");
    let wrong = compile(&APIS.replace("  - id: getUser\n", "  - id: getUser\n    effect: write\n"), CONFIG);
    assert!(codes(&wrong).iter().any(|(code, _)| *code == Code::V2302), "{:?}", codes(&wrong));
}

/// The apis with `expect: {errors: <errors>}` on `getUser`.
fn with_errors_apis(errors: &str) -> String {
    APIS.replace(
        "      operationName: GetUser\n",
        &format!("      operationName: GetUser\n    expect:\n      errors: {errors}\n"),
    )
}

/// The `getUser` api with `expect: {errors: <errors>}`, compiled.
fn with_errors(errors: &str) -> Compiled {
    let apis = APIS.replace(
        "      operationName: GetUser\n",
        &format!("      operationName: GetUser\n    expect:\n      errors: {errors}\n"),
    );
    compile(&apis, &format!("{CONFIG}    vars: {{userId: u1}}\n"))
}

fn codes(compiled: &Compiled) -> Vec<(Code, &str)> {
    compiled.diagnostics.iter().map(|found| (found.code, found.message.as_str())).collect()
}

/// The names of the calls `matcher` makes, outermost first, down its first nested matcher.
fn names(matcher: &Matcher) -> Vec<&str> {
    let Matcher::All(calls) = matcher else { return vec![] };
    let mut found: Vec<&str> = calls.iter().map(|call| call.name.as_str()).collect();
    let nested = calls.iter().find_map(|call| match &call.arg {
        MatcherArg::Matcher(inner) => Some(inner.as_ref()),
        MatcherArg::Matchers(all) => all.first(),
        _ => None,
    });
    found.extend(nested.map(names).unwrap_or_default());
    found
}

fn lowered(errors: &str) -> Vec<String> {
    let compiled = with_errors(errors);
    let program = compiled.program.unwrap_or_else(|| panic!("{errors}: {:?}", compiled.diagnostics));
    let [check] = api(&program, "getUser").expect.checks.as_slice() else { panic!("{errors}") };
    names(&check.matcher).into_iter().map(str::to_owned).collect()
}

const ON_THE_LIST: &str = "an expected error here would be matched against the whole list of errors";

#[test]
fn a_bare_error_on_the_list_is_v2306_without_a_fix_and_some_every_and_none_take_one() {
    for bare in ["{code: FORBIDDEN}", "{$not: {code: FORBIDDEN}}", "{$anyOf: [{code: A}, {$length: 2}]}"] {
        let compiled = with_errors(bare);
        assert_eq!(codes(&compiled), [(Code::V2306, ON_THE_LIST)], "{bare}");
        assert!(compiled.diagnostics.iter().all(|found| found.fixes.is_empty()), "{bare}");
    }
    assert_eq!(lowered("{$some: {code: FORBIDDEN}}"), ["some", "fields"]);
    assert_eq!(lowered("{$not: {$some: {code: FORBIDDEN}}}"), ["not", "some", "fields"]);
    assert_eq!(lowered("{$allOf: [{$none: {code: A}}, {$length: 1}]}"), ["allOf", "none", "fields"]);
    assert_eq!(lowered("{$every: {$not: {code: A}}}"), ["every", "not", "fields"]);
    assert_eq!(lowered("[{code: A}, {message: {$startsWith: x}}]"), ["entries", "fields"]);
}

#[test]
fn a_listed_path_is_v2306_with_the_dotted_path_as_its_certain_fix() {
    let compiled = with_errors("[{path: [user, notes, 0, 'a.b']}]");
    let [found] = compiled.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", compiled.diagnostics) };
    assert_eq!((found.code, found.message.as_str()), (Code::V2306, "an expected error's `path` is dotted, not a list"));
    let [fix] = found.fixes.as_slice() else { panic!("{found:?}") };
    assert_eq!((fix.title.as_str(), fix.certain), ("Write the path as `user.notes[0][\"a.b\"]`", true));
    assert_eq!(fix.edits[0].new_text, "'user.notes[0][\"a.b\"]'");
    let templated = with_errors("[{path: [user, '${var.userId}']}]");
    assert!(templated.diagnostics.iter().all(|found| found.code == Code::V2306 && found.fixes.is_empty()));
    assert_eq!(lowered("[{path: 'user.notes[0]'}]"), ["entries", "fields"]);
}

const NO_CHECK: &str = "`errors` takes `none`, `any`, a list of expected errors or a matcher on the list";
const NO_ENTRY: &str = "an expected error is a map of `message`, `path`, `code` and `extensions`";

#[test]
fn a_value_that_is_no_check_on_the_list_or_no_entry_under_some_every_or_none_is_v2306() {
    for (errors, message) in [
        ("null", NO_CHECK),
        ("false", NO_CHECK),
        ("0", NO_CHECK),
        ("1.5", NO_CHECK),
        ("{$not: null}", NO_CHECK),
        ("{$some: [{code: FORBIDDEN}]}", NO_ENTRY),
        ("{$some: FORBIDDEN}", NO_ENTRY),
        ("{$every: null}", NO_ENTRY),
        ("{$none: 3}", NO_ENTRY),
        ("{$some: {$not: true}}", NO_ENTRY),
    ] {
        let compiled = with_errors(errors);
        assert_eq!(codes(&compiled), [(Code::V2306, message)], "{errors}");
    }
}

#[test]
fn a_listed_path_gets_its_fix_only_when_every_part_is_text_or_a_whole_number() {
    let compiled = with_errors("[{path: [user, 'first name', 0, '1', \"it's\"]}]");
    let [found] = compiled.diagnostics.iter().collect::<Vec<_>>()[..] else { panic!("{:?}", compiled.diagnostics) };
    let [fix] = found.fixes.as_slice() else { panic!("{found:?}") };
    assert_eq!(fix.title, "Write the path as `user[\"first name\"][0][\"1\"][\"it's\"]`");
    assert_eq!(fix.edits[0].new_text, "'user[\"first name\"][0][\"1\"][\"it''s\"]'");
    for part in ["null", "true", "1.5", "~"] {
        let compiled = with_errors(&format!("[{{path: [user, {part}]}}]"));
        let fixes: Vec<_> = compiled.diagnostics.iter().map(|found| (found.code, found.fixes.len())).collect();
        assert_eq!(fixes, [(Code::V2306, 0)], "{part}");
    }
}

/// `apis` as the old spelling wrote it: `body` with `query`.
fn old_spelling() -> String {
    APIS.replace("    graphql:\n      document: ", "    body:\n      query: ")
}

#[test]
fn the_old_body_is_a_v1019_error_that_moves_it_whole_with_a_certain_fix_that_writes_the_new_form() {
    let old = old_spelling();
    let result = compile(&old, &format!("{CONFIG}    vars: {{userId: u1}}\n"));
    let moved: Vec<&Diagnostic> = result.diagnostics.iter().filter(|found| found.code == Code::V1019).collect();
    assert_eq!(moved.len(), 2, "{:?}", result.diagnostics);
    assert!(moved.iter().all(|found| found.fixes.iter().all(|fix| fix.certain) && found.fixes.len() == 1));
    assert!(result.program.is_none() && result.diagnostics.has_errors(), "an old spelling is an error");
    let mut edits: Vec<_> = moved.iter().flat_map(|found| found.fixes[0].edits.clone()).collect();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let mut text = old;
    for edit in edits {
        text.replace_range(edit.range, &edit.new_text);
    }
    assert_eq!(text, APIS, "the fix writes `graphql:` and `document:`");
    compiled_clean(&text);
    assert_eq!(body(api(&compiled(&text), "admin")).document, "query Admin { me { id } }");
}

/// `apis` with the certain fix of every diagnostic in `compiled` applied.
fn fixed(apis: &str, compiled: &Compiled) -> String {
    let mut edits: Vec<_> = compiled
        .diagnostics
        .iter()
        .flat_map(|d| d.fixes.iter().filter(|f| f.certain))
        .flat_map(|f| f.edits.clone())
        .collect();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let mut text = apis.to_owned();
    for edit in edits {
        text.replace_range(edit.range, &edit.new_text);
    }
    text
}

fn compiled_clean(apis: &str) {
    let compiled = compile(apis, &format!("{CONFIG}    vars: {{userId: u1}}\n"));
    assert_eq!(compiled.diagnostics.iter().count(), 0, "{:?}", compiled.diagnostics);
}

#[test]
fn a_body_beside_a_graphql_block_or_without_a_query_is_v2213_and_not_a_move() {
    let apis = "type: graphql\napis:\n  - id: me\n    graphql: {document: '{ me { id } }'}\n    body: {query: '{ other }'}\n  \
                - id: you\n    graphql: {document: '{ you { id } }'}\n    body: {a: 1}\n";
    let compiled = compile(apis, CONFIG);
    let stray: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2213).collect();
    assert_eq!(stray.len(), 2, "{:?}", compiled.diagnostics);
    assert!(stray.iter().all(|found| found.message == "`body` does not apply to a `graphql` api"));
    assert!(compiled.diagnostics.iter().all(|found| found.code != Code::V1019), "{:?}", compiled.diagnostics);
}

#[test]
fn query_stays_the_url_query_string_of_a_graphql_api() {
    let program = compiled(&APIS.replace("  - id: admin\n", "  - id: admin\n    query: {trace: '1'}\n"));
    let admin = api(&program, "admin");
    assert_eq!(admin.query.keys().collect::<Vec<_>>(), ["trace"]);
    assert_eq!(body(admin).document, "query Admin { me { id } }");
}

#[test]
fn a_graphql_block_on_an_http_api_is_v2213() {
    let apis = "apis:\n  - id: get\n    path: /x\n    graphql: {document: '{ me }'}\n";
    let compiled = compile(apis, CONFIG);
    let stray = compiled.diagnostics.iter().filter(|found| found.code == Code::V2213).count();
    assert_eq!(stray, 1, "{:?}", compiled.diagnostics);
}
