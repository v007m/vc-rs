use vc_diagnostics::{Code, Diagnostic};

use crate::testing::feed_config;

/// The V4022 warnings of an api file `apis`, under a config that adds `config`.
fn warnings(config: &str, apis: &str) -> Vec<Diagnostic> {
    let compiled = feed_config(config, apis);
    assert!(compiled.program.is_some(), "{:?}", compiled.diagnostics);
    compiled.diagnostics.iter().filter(|found| found.code == Code::V4022).cloned().collect()
}

fn api(ai: &str) -> String {
    format!("baseUrl: ${{var.apiUrl}}\napis:\n  - id: chat\n    method: POST\n    path: /chat\n    ai: {ai}\n")
}

#[test]
fn a_price_the_table_or_the_config_has_is_not_reported() {
    let config = "ai:\n  prices:\n    acme-large: {input: 2, output: 8}\n";
    for ai in ["{format: openai-chat, price: gpt-4o-mini}", "{format: anthropic, price: acme-large}"] {
        assert_eq!(warnings(config, &api(ai)), [], "{ai}");
    }
}

#[test]
fn a_templated_price_is_left_to_the_run() {
    assert_eq!(warnings("", &api("{format: openai-chat, price: '${var.apiUrl}'}")), []);
}

#[test]
fn an_unknown_price_is_v4022_and_a_close_model_is_its_fix() {
    let found = warnings("", &api("{format: openai-chat, price: gpt-4o-mni}"));
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(warning.message, "`ai.price: gpt-4o-mni` names a model with no price");
    assert_eq!((warning.primary.span.start.line, warning.primary.span.start.column), (6, 38));
    let [fix] = warning.fixes.as_slice() else { panic!("{warning:?}") };
    let [edit] = fix.edits.as_slice() else { panic!("{fix:?}") };
    assert_eq!(edit.new_text, "gpt-4o-mini");
    assert!(warning.help.iter().any(|help| help.contains("`ai.prices`")), "{:?}", warning.help);
}

#[test]
fn a_file_block_price_far_from_every_model_is_v4022_without_a_fix() {
    let apis = "baseUrl: ${var.apiUrl}\nai: {format: custom, paths: {text: answer}, price: in-house}\napis:\n  - id: chat\n    path: /chat\n";
    let found = warnings("", apis);
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(warning.primary.span.start.line, 2);
    assert!(warning.fixes.is_empty(), "{warning:?}");
}

/// The V4023 warnings of an api file `apis`.
fn streams(apis: &str) -> Vec<Diagnostic> {
    let compiled = feed_config("", apis);
    assert!(compiled.program.is_some(), "{:?}", compiled.diagnostics);
    compiled.diagnostics.iter().filter(|found| found.code == Code::V4023).cloned().collect()
}

/// `apis` once `warning`'s one fix is applied.
fn fixed(apis: &str, warning: &Diagnostic) -> String {
    let [fix] = warning.fixes.as_slice() else { panic!("{warning:?}") };
    let [edit] = fix.edits.as_slice() else { panic!("{fix:?}") };
    let mut text = apis.to_owned();
    text.replace_range(edit.range.clone(), &edit.new_text);
    text
}

#[test]
fn an_http_ai_api_asking_for_a_stream_is_v4023_and_the_fix_makes_it_sse() {
    let apis = "baseUrl: ${var.apiUrl}\nai: {format: openai-chat}\napis:\n  - id: chat\n    method: POST\n    path: /chat\n    body: {model: gpt-4o-mini, stream: true}\n";
    let found = streams(apis);
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(warning.message, "an `http` api with an `ai` block asks for a streamed answer");
    assert_eq!((warning.primary.span.start.line, warning.primary.span.start.column), (7, 40));
    let sse = fixed(apis, warning);
    assert!(sse.contains("  - type: sse\n    id: chat\n"), "{sse}");
    assert_eq!(streams(&sse), [], "fixed");
}

#[test]
fn a_gemini_stream_path_is_v4023_and_a_written_type_is_replaced() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: chat\n    type: http\n    method: POST\n    path: /v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse\n    ai: {format: gemini}\n";
    let found = streams(apis);
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(warning.primary.span.start.line, 6);
    assert!(fixed(apis, warning).contains("    type: sse\n"), "{warning:?}");
}

#[test]
fn a_stream_on_an_sse_api_or_without_ai_or_turned_off_is_not_v4023() {
    let api = |extra: &str| {
        format!(
            "baseUrl: ${{var.apiUrl}}\napis:\n  - id: chat\n{extra}    method: POST\n    path: /chat\n    body: {{stream: true}}\n"
        )
    };
    assert_eq!(streams(&api("    type: sse\n    ai: {format: openai-chat}\n")), []);
    assert_eq!(streams(&api("")), [], "no `ai` block");
    assert_eq!(streams(&api("    ai: {format: openai-chat}\n").replace("stream: true", "stream: false")), []);
}
