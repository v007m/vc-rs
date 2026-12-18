use vc_diagnostics::{Code, Diagnostic};

use crate::testing::file;
use crate::{CompileInput, compile};

const CONFIG: &str = "syntaxVersion: 2\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

const APIS: &str = "\
baseUrl: ${var.apiUrl}
apis:
  - id: stream
    type: sse
    method: POST
    path: /chat
    ai: {format: openai-chat}
  - id: whole
    method: POST
    path: /chat
    ai: {format: openai-chat}
  - id: plain
    path: /health
";

const TESTS: &str = "\
tests:
  - id: streams
    call: chat#stream
  - id: answers
    call: chat#whole
  - id: checks
    call: chat#plain
  - id: reusesStream
    steps:
      - test: streams
";

/// The V2 diagnostics of a project with the `chat` apis and tests and the load file `load`.
fn problems(load: &str) -> Vec<Diagnostic> {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/chat/chat.api.yaml", APIS),
        file("services/chat/live.test.yaml", TESTS),
        file("load/peak.load.yaml", load),
    ];
    let compiled = compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().filter(|found| found.code.to_string().starts_with("V2")).cloned().collect()
}

/// A load file of the mix `tests`, scenario `thresholds` and the first entry's `own`.
fn load(tests: &[&str], thresholds: &str, own: &str) -> String {
    let mut mix: Vec<String> =
        tests.iter().map(|test| format!("  - {{test: 'chat.live#{test}', weight: 1}}\n")).collect();
    if let Some(first) = mix.first_mut() {
        *first = format!("  - test: chat.live#{}\n    weight: 1\n    thresholds: {own}\n", tests[0]);
    }
    format!("mix:\n{}stages:\n  - {{duration: 1m, users: 2}}\nthresholds: {thresholds}\n", mix.concat())
}

/// `(line, column, message)` of each diagnostic, all V2213.
fn refused(found: &[Diagnostic]) -> Vec<(u32, u32, String)> {
    assert!(found.iter().all(|found| found.code == Code::V2213), "{found:?}");
    found
        .iter()
        .map(|found| (found.primary.span.start.line, found.primary.span.start.column, found.message.clone()))
        .collect()
}

const ALL: &str = "{firstTokenP95: {$lt: 1s}, perTokenP95: {$lt: 50ms}, outputTokens: {$gte: 1}, cost: {$lt: 1}}";

#[test]
fn a_mix_reaching_a_streamed_ai_api_takes_every_metric() {
    assert_eq!(problems(&load(&["streams"], ALL, ALL)), []);
    assert_eq!(problems(&load(&["reusesStream", "checks"], ALL, ALL)), [], "a reused test's calls count");
}

#[test]
fn token_timings_need_a_streamed_ai_api() {
    let found = problems(&load(&["answers"], ALL, "{firstTokenP50: {$lt: 1s}, cost: {$lt: 1}}"));
    assert_eq!(
        refused(&found),
        [
            (7, 14, "`firstTokenP95` has no value here: no mix test calls an `sse` api with an `ai` block".to_owned()),
            (7, 40, "`perTokenP95` has no value here: no mix test calls an `sse` api with an `ai` block".to_owned()),
            (4, 18, "`firstTokenP50` has no value here: its test calls no `sse` api with an `ai` block".to_owned()),
        ]
    );
    assert!(found[0].help.iter().any(|help| help.contains("or remove `firstTokenP95`")), "{:?}", found[0].help);
}

#[test]
fn tokens_and_cost_need_any_ai_api() {
    let found = problems(&load(&["checks"], "{outputTokens: {$gte: 1}, p95: {$lt: 1s}}", "{cost: {$lt: 1}}"));
    assert_eq!(
        refused(&found),
        [
            (7, 14, "`outputTokens` has no value here: no mix test calls an api with an `ai` block".to_owned()),
            (4, 18, "`cost` has no value here: its test calls no api with an `ai` block".to_owned()),
        ]
    );
}

#[test]
fn an_entry_is_judged_on_its_own_test_and_the_scenario_on_all() {
    let found = problems(&load(&["checks", "streams"], ALL, "{cost: {$lt: 1}}"));
    assert_eq!(refused(&found).len(), 1, "only the plain test's own `cost`: {found:?}");
}

#[test]
fn a_mix_test_that_cannot_be_found_is_left_to_its_own_error() {
    let found = problems(&load(&["missing"], ALL, ALL));
    assert!(found.iter().all(|found| found.code != Code::V2213), "{found:?}");
}
