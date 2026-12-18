use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed;

/// The diagnostics of an api file `apis`, but the `V4` lints.
fn found(apis: &str) -> Vec<Diagnostic> {
    let compiled = feed(apis, "tests: []\n");
    compiled.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4")).cloned().collect()
}

fn one(apis: &str) -> Diagnostic {
    let found = found(apis);
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    diagnostic.clone()
}

/// `(line, column)` where `diagnostic` points.
fn at(diagnostic: &Diagnostic) -> (u32, u32) {
    (diagnostic.primary.span.start.line, diagnostic.primary.span.start.column)
}

/// The text of the api file once `diagnostic`'s fix is applied.
fn fixed(apis: &str, diagnostic: &Diagnostic) -> String {
    let fix = diagnostic.fixes.first().unwrap_or_else(|| panic!("no fix: {diagnostic:?}"));
    let [edit] = fix.edits.as_slice() else { panic!("{fix:?}") };
    let mut text = apis.to_owned();
    text.replace_range(edit.range.clone(), &edit.new_text);
    text
}

#[test]
fn an_unknown_format_is_v2302_with_the_known_ones() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n    ai: {format: openai}\n";
    let diagnostic = one(apis);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2302, (5, 18)));
    let help = diagnostic.help.join(" ");
    for known in ["openai-chat", "openai-responses", "anthropic", "gemini", "custom"] {
        assert!(help.contains(known), "{help}");
    }
}

#[test]
fn ai_on_a_websocket_graphql_or_grpc_api_is_v2213_and_its_fix_removes_it() {
    let websocket = "baseUrl: ${var.apiUrl}\napis:\n  - id: live\n    type: websocket\n    path: /live\n    ai: {format: openai-chat}\n";
    let graphql = "baseUrl: ${var.apiUrl}\ntype: graphql\napis:\n  - id: me\n    graphql: {document: '{ me { id } }'}\n    ai: {format: openai-chat}\n";
    let jsonrpc = "baseUrl: ${var.apiUrl}\ntype: jsonrpc\napis:\n  - id: me\n    jsonrpc: {method: me}\n    ai: {format: anthropic}\n";
    for apis in [websocket, graphql, jsonrpc] {
        let diagnostic = one(apis);
        assert_eq!((diagnostic.code, at(&diagnostic).1), (Code::V2213, 5), "{apis}");
        assert!(diagnostic.message.starts_with("`ai` does not apply to"), "{}", diagnostic.message);
        assert!(!fixed(apis, &diagnostic).contains("ai:"));
    }
}

#[test]
fn a_files_block_on_a_file_whose_type_reads_no_answer_is_v2213() {
    let apis =
        "baseUrl: ${var.apiUrl}\ntype: websocket\nai: {format: openai-chat}\napis:\n  - id: live\n    path: /live\n";
    let diagnostic = one(apis);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2213, (3, 1)));
    assert_eq!(diagnostic.message, "`ai` does not apply to a `websocket` file");
    assert_eq!(
        fixed(apis, &diagnostic),
        "baseUrl: ${var.apiUrl}\ntype: websocket\napis:\n  - id: live\n    path: /live\n"
    );
}

#[test]
fn an_sse_file_and_api_take_a_provider_format() {
    let apis = "baseUrl: ${var.apiUrl}\ntype: sse\nai: {format: anthropic}\napis:\n  - id: claude\n    method: POST\n    path: /v1/messages\n";
    assert_eq!(found(apis), []);
}

#[test]
fn paths_beside_a_provider_format_is_v2213_and_its_fix_removes_them() {
    let apis = "\
baseUrl: ${var.apiUrl}
apis:
  - id: chat
    path: /chat
    ai:
      format: openai-chat
      paths:
        text: answer
";
    let diagnostic = one(apis);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2213, (7, 7)));
    assert_eq!(diagnostic.message, "`paths` does not apply to `format: openai-chat`");
    let left = fixed(apis, &diagnostic);
    assert!(left.ends_with("    ai:\n      format: openai-chat\n"), "{left}");
}

#[test]
fn paths_on_a_files_provider_block_is_v2213_once() {
    let apis = "\
baseUrl: ${var.apiUrl}
ai:
  format: gemini
  paths: {text: answer}
apis:
  - id: one
    path: /one
  - id: two
    path: /two
";
    let diagnostic = one(apis);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2213, (4, 3)));
}

#[test]
fn custom_without_paths_is_v2211_in_the_block_that_names_it() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    path: /ask\n    ai: {format: custom}\n";
    let diagnostic = one(apis);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2211, (5, 10)));
    assert_eq!(diagnostic.message, "`format: custom` needs `paths.text`");
}

#[test]
fn custom_paths_without_text_is_v2211() {
    let apis =
        "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    path: /ask\n    ai: {format: custom, paths: {model: m}}\n";
    let diagnostic = one(apis);
    assert_eq!(diagnostic.code, Code::V2211);
    assert!(diagnostic.message.contains("`text`"), "{}", diagnostic.message);
}

#[test]
fn a_files_custom_paths_serve_its_apis() {
    let apis = "\
baseUrl: ${var.apiUrl}
ai: {format: custom, paths: {text: answer}}
apis:
  - id: ask
    path: /ask
  - id: priced
    path: /priced
    ai: {price: rag-v3}
";
    assert_eq!(found(apis), []);
}

#[test]
fn custom_on_an_sse_api_is_v2213() {
    let own = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    type: sse\n    path: /ask\n    ai: {format: custom, paths: {text: answer}}\n";
    let diagnostic = one(own);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2213, (6, 18)));
    assert_eq!(diagnostic.message, "`format: custom` does not apply to an `sse` api");
    let inherited = "baseUrl: ${var.apiUrl}\nai: {format: custom, paths: {text: answer}}\napis:\n  - id: ask\n    type: sse\n    path: /ask\n";
    let diagnostic = one(inherited);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2213, (2, 14)));
    assert_eq!(diagnostic.secondary.len(), 1, "the api's `type` is shown");
}

#[test]
fn a_block_with_no_format_anywhere_is_v1005() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    path: /chat\n    ai: {price: gpt-4o-mini}\n";
    let diagnostic = one(apis);
    assert_eq!(diagnostic.code, Code::V1005);
    assert_eq!(diagnostic.message, "an `ai` block needs `format`");
    let file =
        "baseUrl: ${var.apiUrl}\nai: {price: gpt-4o-mini}\napis:\n  - id: a\n    path: /a\n  - id: b\n    path: /b\n";
    let diagnostic = one(file);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V1005, (2, 6)), "once, on the file's block");
}

#[test]
fn ai_false_turns_the_files_block_off_and_ai_true_is_v2302() {
    let off =
        "baseUrl: ${var.apiUrl}\nai: {format: openai-chat}\napis:\n  - id: models\n    path: /models\n    ai: false\n";
    assert_eq!(found(off), []);
    let on =
        "baseUrl: ${var.apiUrl}\nai: {format: openai-chat}\napis:\n  - id: models\n    path: /models\n    ai: true\n";
    let diagnostic = one(on);
    assert_eq!((diagnostic.code, at(&diagnostic)), (Code::V2302, (6, 9)));
}
