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
