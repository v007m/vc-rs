use vc_diagnostics::{Code, Diagnostic, Severity};
use vc_model::{AiFormatName, PluginFormatRef};

use crate::testing::file;
use crate::{CompileInput, Compiled, PluginFormatInput, PluginFormats, TypeState};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

/// [`CONFIG`] listing plugin `geminiArray`.
const LISTED: &str = "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: geminiArray\n    source: path:plugins/geminiArray\n";

/// The `ask` api reading its answer with `ai`, on line 6.
fn api(ai: &str) -> String {
    format!("baseUrl: ${{var.apiUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {ai}\n")
}

/// Format `gemini-array` from plugin `geminiArray`, in `state`.
fn reader(state: &TypeState) -> PluginFormats {
    let added = PluginFormatInput { plugin: "geminiArray".into(), state: state.clone() };
    PluginFormats::from([("gemini-array".to_owned(), added)])
}

/// The project of `config` and the `feed` api file `apis`, with the tests `tests`, compiled with
/// `formats`.
fn compiled(config: &str, (apis, tests): (&str, &str), formats: PluginFormats) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/feed/feed.api.yaml", apis),
        file("services/feed/live.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, plugin_formats: formats, ..CompileInput::default() })
}

/// The diagnostics of `apis`, with `gemini-array` ready.
fn all(apis: &str) -> Vec<Diagnostic> {
    compiled(CONFIG, (apis, "tests: []\n"), reader(&TypeState::Ready)).diagnostics.iter().cloned().collect()
}

fn said(apis: &str) -> Vec<(Code, String)> {
    all(apis).into_iter().map(|found| (found.code, found.message)).collect()
}

/// `(line, column)` where `diagnostic` points.
fn at(diagnostic: &Diagnostic) -> (u32, u32) {
    (diagnostic.primary.span.start.line, diagnostic.primary.span.start.column)
}

#[test]
fn a_ready_plugin_s_format_is_clean_and_its_spec_names_the_plugin() {
    let apis = api("{format: gemini-array, price: gemini-2.5-flash}");
    assert_eq!(said(&apis), []);
    let compiled = compiled(CONFIG, (&apis, "tests: []\n"), reader(&TypeState::Ready));
    let program = compiled.program.unwrap();
    let spec = program.apis.values().find_map(|api| api.ai.clone()).unwrap();
    assert_eq!(spec.format, AiFormatName::Plugin);
    assert_eq!(spec.plugin, Some(PluginFormatRef { plugin: "geminiArray".into(), name: "gemini-array".into() }));
    assert_eq!(spec.paths, None);
}

#[test]
fn a_word_that_is_no_lowercase_word_is_still_the_shape_s_v2302() {
    let found = all(&api("{format: Gemini_Array}"));
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((diagnostic.code, at(diagnostic)), (Code::V2302, (6, 18)));
}

#[test]
fn a_format_no_plugin_adds_is_v2302_with_the_close_one_or_the_add_help() {
    let found = all(&api("{format: gemini-aray}"));
    let [close] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((close.code, at(close)), (Code::V2302, (6, 18)));
    let fixed: Vec<&str> = close.fixes.iter().flat_map(|fix| &fix.edits).map(|edit| edit.new_text.as_str()).collect();
    assert_eq!(fixed, ["gemini-array"], "the added format is offered: {close:?}");
    let found = all(&api("{format: ndjson}"));
    let [far] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(far.code, Code::V2302);
    assert!(far.help.iter().any(|help| help == "a plugin format needs `vc plugin add <source>`"), "{far:?}");
    let none = compiled(CONFIG, (&api("{format: gemini-array}"), "tests: []\n"), PluginFormats::new());
    let codes: Vec<Code> = none.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V2302], "check before add");
}

#[test]
fn a_file_s_block_is_checked_the_same_way() {
    let apis = "baseUrl: ${var.apiUrl}\nai: {format: ndjson}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n";
    let found = all(apis);
    let [diagnostic] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((diagnostic.code, at(diagnostic)), (Code::V2302, (2, 14)));
    let defaulted =
        "baseUrl: ${var.apiUrl}\nai: {format: gemini-array}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n";
    assert_eq!(said(defaulted), []);
}

#[test]
fn a_format_whose_plugin_a_run_cannot_use_and_the_config_does_not_list_is_v5120() {
    let state = TypeState::NotInstalled;
    let found = compiled(CONFIG, (&api("{format: gemini-array}"), "tests: []\n"), reader(&state)).diagnostics;
    let found: Vec<&Diagnostic> = found.iter().collect();
    let [warning] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((warning.code, warning.severity, at(warning)), (Code::V5120, Severity::Warning, (6, 18)));
    assert!(
        warning.message.starts_with("a run cannot use plugin `geminiArray`, which adds format `gemini-array`: "),
        "{}",
        warning.message
    );
    assert!(warning.notes.iter().any(|note| note.contains("each call fails (V5118)")), "{warning:?}");
    let listed = compiled(LISTED, (&api("{format: gemini-array}"), "tests: []\n"), reader(&state));
    assert!(listed.diagnostics.iter().all(|found| found.code != Code::V5120 || at(found).0 != 6), "{listed:?}");
}

#[test]
fn a_plugin_format_on_an_sse_api_is_v2213_and_paths_beside_it_are_removed() {
    let sse = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    type: sse\n    method: POST\n    path: /chat\n    ai: {format: gemini-array}\n";
    let found = all(sse);
    let [streamed] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((streamed.code, at(streamed)), (Code::V2213, (7, 18)));
    assert_eq!(streamed.message, "`format: gemini-array` does not apply to an `sse` api");
    assert_eq!(streamed.primary.text, "plugin formats read whole bodies");
    assert_eq!(streamed.secondary.len(), 1, "the api's type: {streamed:?}");
    let pathed = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai:\n      format: gemini-array\n      paths: {text: answer}\n";
    let found = all(pathed);
    let [paths] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((paths.code, paths.message.as_str()), (Code::V2213, "`paths` does not apply to `format: gemini-array`"));
    let [edit] = paths.fixes[0].edits.as_slice() else { panic!("{paths:?}") };
    let mut text = pathed.to_owned();
    text.replace_range(edit.range.clone(), &edit.new_text);
    assert!(!text.contains("paths"), "{text}");
}

#[test]
fn a_loop_on_a_plugin_format_is_v2224_naming_the_format() {
    let tests = "tests:\n  - id: talks\n    steps:\n      - call: feed#ask\n        body: {contents: []}\n        loop: {max: 3}\n";
    let compiled = compiled(CONFIG, (&api("{format: gemini-array}"), tests), reader(&TypeState::Ready));
    let unfit = compiled.diagnostics.iter().find(|found| found.code == Code::V2224).unwrap();
    assert_eq!(
        unfit.message,
        "`feed#ask` cannot hold a conversation: its format `gemini-array` does not converse: a plugin format reads answers only"
    );
    assert!(unfit.help.iter().any(|help| help.contains("ai: {format: openai-chat}")), "{unfit:?}");
}

#[test]
fn a_streamed_body_over_http_is_no_v4023_for_a_plugin_format() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /v1/models/g:streamGenerateContent\n    ai: {format: gemini-array}\n";
    assert_eq!(said(apis), [], "a whole-body plugin may read a streamed array");
}

#[test]
fn a_judge_api_read_by_a_plugin_format_is_not_held_to_logprobs() {
    let apis = "baseUrl: ${var.apiUrl}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n    ai: {format: openai-chat}\n    expect:\n      scores:\n        kind: {scorer: judge, judge: feed#strict, rubric: be kind, logprobs: true}\n  - id: strict\n    method: POST\n    path: /judge\n    ai: {format: gemini-array}\n    body: {contents: \"${prompt.messages}\"}\n";
    let found = said(apis);
    assert!(found.iter().all(|(code, _)| *code != Code::V2219), "{found:?}");
}
