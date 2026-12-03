use vc_diagnostics::Code;
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::{CompileInput, Compiled};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// The users apis with one `graphql` api whose `graphql` block is `body`.
fn compile(body: &str) -> Compiled {
    compile_under("graphql", body)
}

/// The same, with the block written under `key`: `body` is the old spelling.
fn compile_under(key: &str, body: &str) -> Compiled {
    let apis = format!("type: graphql\nbaseUrl: ${{var.baseUrl}}\napis:\n  - id: me\n    {key}:\n{body}");
    let tests = "tests:\n  - id: getsMe\n    call: users#me\n";
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", &apis),
        file("services/users/crud.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

/// The code, message and line of each diagnostic `body` gives.
fn found(body: &str) -> Vec<(Code, String, u32)> {
    let compiled = compile(body);
    compiled
        .diagnostics
        .iter()
        .map(|found| (found.code, found.message.clone(), found.primary.span.start.line))
        .collect()
}

#[test]
fn a_graphql_block_takes_its_three_keys() {
    let compiled = compile(
        "      document: 'query GetMe($id: Int) { me { id } }'\n      variables: {id: 1}\n      operationName: GetMe\n",
    );
    assert!(compiled.diagnostics.is_empty(), "{:?}", compiled.diagnostics);
    assert!(compiled.program.is_some());
}

#[test]
fn a_misspelt_old_body_key_is_v2213_with_the_close_key_as_its_fix() {
    let compiled =
        compile_under("body", "      query: '{ me { id } }'\n      varibles: {id: 1}\n      extensions: {}\n");
    let found: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code != Code::V1019).collect();
    let [misspelt, other] = found.as_slice() else { panic!("{:?}", compiled.diagnostics) };
    assert_eq!(
        (misspelt.code, misspelt.message.as_str()),
        (Code::V2213, "`varibles` does not apply to a `graphql` api's `body`")
    );
    assert_eq!(misspelt.primary.span.start.line, 7);
    assert_eq!(misspelt.fixes[0].title, "Replace with variables");
    assert!(!misspelt.fixes[0].certain, "a near key is a suggestion (D952)");
    assert_eq!((other.code, other.primary.span.start.line), (Code::V2213, 8));
    assert!(other.fixes.is_empty(), "no key is close to `extensions`");
    assert!(compiled.program.is_none());
}

#[test]
fn a_document_that_is_not_text_is_v2302() {
    let message = "`document` takes a GraphQL document as text, found an integer".to_owned();
    assert_eq!(found("      document: 42\n"), [(Code::V2302, message, 6)]);
    for (document, kind) in [("null", "null"), ("[a]", "a list")] {
        let message = format!("expected a text or a map of `$file`, found {kind}");
        assert_eq!(found(&format!("      document: {document}\n")), [(Code::V2302, message, 6)], "{document}");
    }
}

#[test]
fn a_file_document_names_a_document_file_by_a_literal_path() {
    let message = "a `document` `$file` takes the literal path of a `.graphql` or `.gql` file".to_owned();
    for path in ["me.json", "'${var.doc}.graphql'"] {
        assert_eq!(
            found(&format!("      document: {{$file: {path}}}\n")),
            [(Code::V2302, message.clone(), 6)],
            "{path}"
        );
    }
}

#[test]
fn an_operation_name_is_read_as_written() {
    let template = "`operationName` takes the operation's name as written, not a template".to_owned();
    let body = "      document: 'query GetMe { me { id } }'\n      operationName: ${var.op}\n";
    assert_eq!(found(body), [(Code::V2302, template, 7)]);
    let number = "`operationName` takes the operation's name as text, found an integer".to_owned();
    assert_eq!(found("      document: '{ me { id } }'\n      operationName: 7\n"), [(Code::V2302, number, 7)]);
}

#[test]
fn an_http_api_body_is_not_a_graphql_body() {
    let apis = "baseUrl: http://x\napis:\n  - id: make\n    method: POST\n    path: /users\n    body: {varibles: 1, query: 42}\n";
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", apis),
        file("services/users/crud.test.yaml", "tests:\n  - id: makesUser\n    call: users#make\n"),
    ];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    assert!(compiled.diagnostics.is_empty(), "{:?}", compiled.diagnostics);
}
