use serde_json::json;
use vc_diagnostics::{Code, Diagnostic, Severity};
use vc_model::{CheckKind, Matcher, Part, PluginScoreRef, PluginScorerOf, ScorerName, TemplateValue};

use crate::testing::file;
use crate::{CompileInput, Compiled, PluginScorerInput, PluginScorers, TypeState};

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

/// [`CONFIG`] listing plugin `guard`.
const LISTED: &str = "syntaxVersion: 2\nproject: shop\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: guard\n    source: path:plugins/guard\n";

const AI: &str = "    ai: {format: openai-chat}\n";

/// The `ask` api, with an `ai` block when `ai` is [`AI`], whose `expect.scores` holds `civil:
/// entry`, a flow map, on line 9 (8 without `ai`).
fn api(ai: &str, entry: &str) -> String {
    format!(
        "baseUrl: ${{var.apiUrl}}\napis:\n  - id: ask\n    method: POST\n    path: /chat\n{ai}    expect:\n      scores:\n        civil: {entry}\n"
    )
}

/// Scorer `toxicity` from plugin `guard`, which scores text, in `state`, whose schema takes
/// `attributes`, a list of four words, and `mode`; and scorer `faces`, which scores an image.
fn guard(state: &TypeState) -> PluginScorers {
    let schema = json!({
        "type": "object",
        "properties": {
            "attributes": {"type": "array", "items": {"enum": ["toxicity", "insult", "threat", "obscene"]}},
            "mode": {"enum": ["fast", "full"]}
        },
        "required": ["attributes"],
        "additionalProperties": false
    });
    let added = |of, schema| PluginScorerInput { plugin: "guard".into(), schema, of, state: state.clone() };
    PluginScorers::from([
        ("toxicity".to_owned(), added(PluginScorerOf::Text, Some(schema))),
        ("faces".to_owned(), added(PluginScorerOf::Image, Some(json!({"type": "object"})))),
    ])
}

/// The project of `config` and the `feed` api file `apis`, compiled with `scorers`.
fn compiled(config: &str, apis: &str, scorers: PluginScorers) -> Compiled {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/feed/feed.api.yaml", apis),
        file("services/feed/live.test.yaml", "tests: []\n"),
    ];
    crate::compile(CompileInput { files, plugin_scorers: scorers, ..CompileInput::default() })
}

/// The diagnostics but the `V4` lints of `entry`, scored on the `ai` api, with `guard` ready.
fn found(entry: &str) -> Vec<Diagnostic> {
    let compiled = compiled(CONFIG, &api(AI, entry), guard(&TypeState::Ready));
    compiled.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4")).cloned().collect()
}

fn said(entry: &str) -> Vec<(Code, String)> {
    found(entry).into_iter().map(|found| (found.code, found.message)).collect()
}

#[test]
fn a_ready_plugin_s_entry_that_fits_its_schema_is_clean_its_own_mode_included() {
    assert_eq!(said("{scorer: toxicity, attributes: [insult], mode: fast, threshold: 0.5}"), []);
    assert_eq!(said("{scorer: toxicity, attributes: ['${response.body.kind}']}"), [], "a run renders a template");
    assert_eq!(said("{scorer: faces, of: '${response.body.avatar}'}"), []);
}

#[test]
fn a_scorer_no_plugin_adds_is_v2302_with_the_close_one_or_the_add_help() {
    let close = found("{scorer: toxicty, attributes: [insult]}");
    let [wrong] = close.as_slice() else { panic!("{close:?}") };
    assert_eq!(wrong.code, Code::V2302);
    assert_eq!(wrong.fixes[0].edits[0].new_text, "toxicity");
    let built_in = found("{scorer: tolCalls, expected: []}");
    assert_eq!(
        built_in.iter().map(|found| found.fixes[0].edits[0].new_text.as_str()).collect::<Vec<_>>(),
        ["toolCalls"]
    );
    let far = found("{scorer: sentiment, polarity: positive}");
    let [unknown] = far.as_slice() else { panic!("{far:?}") };
    assert_eq!(unknown.code, Code::V2302, "and `polarity` is no V1004: the entry may be a plugin's");
    assert!(unknown.help.iter().any(|help| help == "a plugin scorer needs `vc plugin add <source>`"), "{unknown:?}");
    assert_eq!(said("{scorer: tool_calls}").first().map(|(code, _)| *code), Some(Code::V2302), "not a camelCase word");
}

#[test]
fn an_entry_that_breaks_a_ready_plugin_s_schema_is_v2328_at_the_value_else_at_the_scorer() {
    let found = found("{scorer: toxicity, attributes: [toxic]}");
    let [broken] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!(broken.code, Code::V2328);
    assert!(
        broken
            .message
            .starts_with("the `civil` score does not fit plugin `guard`'s `toxicity` schema at `/attributes/0`: "),
        "{}",
        broken.message
    );
    assert_eq!((broken.primary.span.start.line, broken.primary.span.start.column), (9, 48));
    let bare = self::found("{scorer: toxicity}");
    let [missing] = bare.as_slice() else { panic!("{bare:?}") };
    assert_eq!((missing.code, missing.primary.span.start.column), (Code::V2328, 25), "checked as `{{}}`, at `scorer`");
    let stray = said("{scorer: toxicity, attributes: [insult], level: 2}");
    assert_eq!(stray.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V2328]);
}

#[test]
fn a_secret_in_a_plugin_entry_is_v2327_in_any_state() {
    let entry = "{scorer: toxicity, of: '${secret.API_KEY}', attributes: [insult]}";
    for state in [TypeState::Ready, TypeState::NotInstalled] {
        let compiled = compiled(LISTED, &api(AI, entry), guard(&state));
        let masked: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2327).collect();
        assert_eq!(masked.len(), 1, "{state:?}: {:?}", compiled.diagnostics);
        assert_eq!(masked[0].message, "`${secret.API_KEY}` would reach plugin scorer `toxicity` masked as ••••");
        assert!(masked[0].help[0].contains("`secrets/get`"));
    }
}

#[test]
fn a_scorer_whose_plugin_a_run_cannot_use_is_v5120_unless_listed_and_goes_unchecked() {
    let entry = "{scorer: toxicity, attributes: [toxic]}";
    let unlisted = compiled(CONFIG, &api(AI, entry), guard(&TypeState::NotInstalled));
    let found: Vec<_> = unlisted.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4")).collect();
    let [warned] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((warned.code, warned.severity), (Code::V5120, Severity::Warning));
    assert_eq!(warned.message, "a run cannot use plugin `guard`, which adds scorer `toxicity`: not installed");
    let listed = compiled(LISTED, &api(AI, entry), guard(&TypeState::NotInstalled));
    assert!(
        listed.diagnostics.iter().all(|found| found.code.to_string().starts_with("V4")),
        "{:?}",
        listed.diagnostics
    );
}

#[test]
fn of_left_out_is_v1005_where_the_scorer_reads_no_default_or_the_api_has_no_ai() {
    assert_eq!(
        said("{scorer: faces}"),
        [(Code::V1005, "a `faces` score, whose plugin scores an image, needs `of`".to_owned())]
    );
    let plain = compiled(CONFIG, &api("", "{scorer: toxicity, attributes: [insult]}"), guard(&TypeState::Ready));
    let codes: Vec<_> = plain.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V1005]);
    assert_eq!(
        said("{scorer: toxicity, attributes: [insult], threshold: 2}").first().map(|(code, _)| *code),
        Some(Code::V2218)
    );
}

#[test]
fn a_plugin_entry_builds_a_spec_that_names_its_plugin_with_its_own_keys_as_config() {
    let compiled = compiled(
        CONFIG,
        &api(AI, "{scorer: toxicity, attributes: [insult], threshold: 0.5}"),
        guard(&TypeState::Ready),
    );
    let program = compiled.program.unwrap_or_else(|| panic!("{:?}", compiled.diagnostics));
    let api = program.apis.values().next().unwrap();
    let check = api.expect.checks.iter().find(|check| check.kind == CheckKind::Score).unwrap();
    let Matcher::Score(spec) = &check.matcher else { panic!("{check:?}") };
    let plugin = PluginScoreRef { plugin: "guard".into(), name: "toxicity".into(), of: PluginScorerOf::Text };
    assert_eq!((spec.scorer, spec.plugin.as_ref(), spec.name()), (ScorerName::Plugin, Some(&plugin), "toxicity"));
    assert_eq!(spec.config.keys().collect::<Vec<_>>(), ["attributes"]);
    let TemplateValue::String(of) = &spec.of else { panic!("{:?}", spec.of) };
    assert!(matches!(of.parts.as_slice(), [Part::Ref(_)]), "the text, as a text scorer reads by default");
}
