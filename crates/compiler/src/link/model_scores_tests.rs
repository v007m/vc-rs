use std::collections::BTreeSet;

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{CheckKind, Matcher, ModelRef, Program, RubricId, ScoreSpec, SourcePath};

use crate::testing::file;
use crate::{CompileInput, Compiled};

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";

/// The judges: `strict` reads `prompt` and answers in `openai-chat`.
const JUDGES: &str = "\
baseUrl: https://api.openai.com
ai: {format: openai-chat}
apis:
  - id: strict
    method: POST
    path: /v1/chat/completions
    body: {model: gpt-4.1-mini-2025-04-14, temperature: 0, messages: \"${prompt.messages}\"}
";

/// An embeddings api, written after [`JUDGES`]'s.
const SMALL: &str = "  - id: small\n    method: POST\n    path: /v1/embeddings\n    ai: {format: openai-embeddings}\n    body: {model: text-embedding-3-small, input: \"${prompt.texts}\"}\n";

/// The api under test.
const ASSISTANT: &str = "\
baseUrl: https://llm.acme.test
ai: {format: openai-chat}
apis:
  - id: ask
    method: POST
    path: /v1/chat/completions
    vars: {question: How long do refunds take?}
    body: {model: o3-mini, messages: [{role: user, content: \"${var.question}\"}]}
";

/// A test calling `assistant#ask` whose `expect.scores` holds `relevant:` with `entry`, a block
/// map indented by ten spaces, from line 8.
fn tests(entry: &str) -> String {
    format!(
        "tests:\n  - id: answersOnTopic\n    call: assistant#ask\n    vars: {{question: How long do refunds take?}}\n    expect:\n      scores:\n        relevant:\n{entry}"
    )
}

/// A `judge` entry naming `judges#strict` with `rubric`, then `more` lines.
fn judge(rubric: &str, more: &str) -> String {
    format!("          scorer: judge\n          judge: judges#strict\n          rubric: {rubric}\n{more}")
}

/// The project with `judges` and `tests`, and `extra` files, every one of which is listed.
fn project(judges: &str, tests: &str, extra: &[(&str, &str)]) -> Compiled {
    let mut files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/judges/judges.api.yaml", judges),
        file("services/assistant/assistant.api.yaml", ASSISTANT),
        file("services/assistant/answers.test.yaml", tests),
    ];
    files.extend(extra.iter().map(|(path, text)| file(path, text)));
    let assets: BTreeSet<SourcePath> = extra.iter().map(|(path, _)| SourcePath::new(path).unwrap()).collect();
    crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() })
}

fn found(compiled: &Compiled) -> Vec<(Code, String)> {
    compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect()
}

fn one(compiled: &Compiled) -> Diagnostic {
    let all: Vec<_> = compiled.diagnostics.iter().cloned().collect();
    let [diagnostic] = all.as_slice() else { panic!("{all:?}") };
    diagnostic.clone()
}

/// The text each fix of `diagnostic` writes.
fn fixes(diagnostic: &Diagnostic) -> Vec<&str> {
    diagnostic.fixes.iter().flat_map(|fix| &fix.edits).map(|edit| edit.new_text.as_str()).collect()
}

/// The score the test's call checks.
fn spec(program: &Program) -> ScoreSpec {
    let checks = program.actions.iter().flat_map(|action| &action.expect.checks);
    let scores = checks.filter(|check| check.kind == CheckKind::Score);
    let specs: Vec<_> =
        scores.filter_map(|check| if let Matcher::Score(spec) = &check.matcher { Some(spec) } else { None }).collect();
    let [spec] = specs.as_slice() else { panic!("{specs:?}") };
    (***spec).clone()
}

fn api_named(program: &Program, full: &str) -> vc_model::ApiId {
    *program.apis.keys().find(|id| program.str(id.sym()) == Some(full)).unwrap()
}

#[test]
fn a_judge_score_names_its_api_and_rubric_and_the_program_carries_the_rubric() {
    let compiled = project(JUDGES, &tests(&judge("answerRelevance", "          question: ${var.question}\n")), &[]);
    assert_eq!(found(&compiled), []);
    let program = compiled.program.unwrap();
    let spec = spec(&program);
    let model = ModelRef { api: api_named(&program, "judges#strict"), rubric: Some(RubricId::new("answerRelevance")) };
    assert_eq!(spec.model, Some(model));
    assert_eq!(spec.config.keys().collect::<Vec<_>>(), ["question"], "the api and rubric move into `model`");
    assert_eq!(program.rubrics.keys().map(RubricId::as_str).collect::<Vec<_>>(), ["answerRelevance"]);
    assert!(program.rubrics[&RubricId::new("answerRelevance")].preset);
}

#[test]
fn an_embedding_score_names_an_api_that_reads_vectors() {
    let entry = "          scorer: embedding\n          api: judges#small\n          expected: Refunds take 5 to 7 working days.\n          threshold: 0.85\n";
    let compiled = project(&format!("baseUrl: https://api.openai.com\napis:\n{SMALL}"), &tests(entry), &[]);
    assert_eq!(found(&compiled), []);
    let program = compiled.program.unwrap();
    let spec = spec(&program);
    assert_eq!(spec.model, Some(ModelRef { api: api_named(&program, "judges#small"), rubric: None }));
    assert!(program.rubrics.is_empty());
    let chat = entry.replace("judges#small", "judges#strict");
    let found = one(&project(JUDGES, &tests(&chat), &[]));
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V2219, "the `openai-chat` format reads no vectors, which an `embedding` score compares")
    );
}

#[test]
fn a_custom_embeddings_api_serves_a_score_only_when_its_paths_read_vectors() {
    let entry = "          scorer: embedding\n          api: judges#small\n          expected: Refunds take 5 to 7 working days.\n";
    let custom = |paths: &str| {
        let small =
            SMALL.replace("ai: {format: openai-embeddings}", &format!("ai: {{format: custom, paths: {{{paths}}}}}"));
        project(&format!("baseUrl: https://api.openai.com\napis:\n{small}"), &tests(entry), &[])
    };
    let vectors = custom("text: note, vectors: \"data[*].embedding\"");
    assert_eq!(found(&vectors), []);
    let program = vectors.program.unwrap();
    let read = |api: &vc_model::Api| api.ai.clone().filter(|ai| ai.format == vc_model::AiFormatName::Custom);
    let small = program.apis.values().find_map(read).unwrap();
    assert_eq!(small.paths.and_then(|paths| paths.vectors).map(|path| path.segments.len()), Some(3));
    let found = one(&custom("text: note"));
    let message = "the `custom` format's `paths` read no `vectors`, which an `embedding` score compares";
    assert_eq!((found.code, found.message.as_str()), (Code::V2219, message));
}

#[test]
fn an_unknown_or_templated_judge_api_is_reported_where_it_is_written() {
    // The judges' api is then named by no score, so its `${prompt…}` is V2221 as well.
    let unknown = project(JUDGES, &tests(&judge("coherence", "").replace("judges#strict", "judges#strct")), &[]);
    let codes: Vec<_> = unknown.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V2003, Code::V2221]);
    let unknown = unknown.diagnostics.iter().next().unwrap();
    assert_eq!(unknown.message, "unknown api `judges#strct`");
    assert_eq!((unknown.primary.span.start.line, fixes(unknown)), (9, vec!["judges#strict"]));
    let templated = project(JUDGES, &tests(&judge("coherence", "").replace("judges#strict", "${var.judge}")), &[]);
    let templated = templated.diagnostics.iter().next().unwrap();
    assert_eq!((templated.code, templated.primary.span.start.line), (Code::V2302, 9));
}

#[test]
fn a_judge_api_with_no_ai_block_is_v2219_and_the_fix_adds_one() {
    let judges = JUDGES.replace("ai: {format: openai-chat}\n", "");
    let found = one(&project(&judges, &tests(&judge("coherence", "")), &[]));
    assert_eq!((found.code, found.message.as_str()), (Code::V2219, "the api a `judge` score names has no `ai` block"));
    assert_eq!(fixes(&found), ["ai: {format: openai-chat}\n    "]);
}

#[test]
fn a_judge_api_that_reads_no_prompt_or_acts_like_a_step_is_v2219() {
    let judges = JUDGES.replace("messages: \"${prompt.messages}\"", "messages: []").replace(
        "    path: /v1/chat/completions\n",
        "    path: /v1/chat/completions\n    expect: {status: 200}\n    save: {verdict: \"${response.body.id}\"}\n",
    );
    let found = found(&project(&judges, &tests(&judge("coherence", "")), &[]));
    let said: Vec<_> = found.iter().map(|(code, message)| (*code, message.as_str())).collect();
    assert_eq!(
        said,
        [
            (Code::V2219, "the api a `judge` score names has `expect`"),
            (Code::V2219, "the api a `judge` score names has `save`"),
            (Code::V2219, "the api a `judge` score names reads no `${prompt…}`"),
        ]
    );
}

#[test]
fn logprobs_on_a_format_without_them_is_v2219_and_the_fix_samples_instead() {
    let judges = JUDGES.replace("ai: {format: openai-chat}", "ai: {format: anthropic}");
    let found = one(&project(&judges, &tests(&judge("coherence", "          logprobs: true\n")), &[]));
    assert_eq!((found.code, found.message.as_str()), (Code::V2219, "the `anthropic` format reads no logprobs"));
    assert_eq!(fixes(&found), ["samples: 20"]);
    let chat = project(JUDGES, &tests(&judge("coherence", "          logprobs: true\n")), &[]);
    assert_eq!(chat.diagnostics.iter().count(), 0, "{:?}", chat.diagnostics);
}

#[test]
fn an_unknown_rubric_is_v2220_with_the_close_preset_as_the_fix() {
    let found = one(&project(JUDGES, &tests(&judge("answerRelevence", "          question: ${var.question}\n")), &[]));
    assert_eq!((found.code, found.message.as_str()), (Code::V2220, "no rubric has the ID `answerRelevence`"));
    assert_eq!((found.primary.span.start.line, fixes(&found)), (10, vec!["answerRelevance"]));
}

#[test]
fn a_rubric_that_needs_an_input_the_entry_leaves_out_is_v2220_and_the_fix_adds_it() {
    let found = one(&project(JUDGES, &tests(&judge("answerRelevance", "")), &[]));
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V2220, "the rubric `answerRelevance` needs `question`, which the entry does not give")
    );
    assert_eq!(fixes(&found), ["question: ${var.question}\n          "]);
    let reference = one(&project(JUDGES, &tests(&judge("correctness", "")), &[]));
    assert_eq!(reference.message, "the rubric `correctness` needs `reference`, which the entry does not give");
}

#[test]
fn a_mode_s_key_left_out_is_v1005_and_against_outside_pairwise_is_v1004() {
    let reference = one(&project(JUDGES, &tests(&judge("correctness", "          mode: reference\n")), &[]));
    assert_eq!(
        (reference.code, reference.message.as_str()),
        (Code::V1005, "a `judge` score in `reference` mode needs `reference`")
    );
    let pairwise = one(&project(JUDGES, &tests(&judge("coherence", "          mode: pairwise\n")), &[]));
    assert_eq!(pairwise.message, "a `judge` score in `pairwise` mode needs `against`");
    let against = one(&project(JUDGES, &tests(&judge("coherence", "          against: An older answer.\n")), &[]));
    assert_eq!((against.code, against.message.as_str()), (Code::V1004, "`against` does not apply in `single` mode"));
    assert_eq!(fixes(&against), [""]);
    let both = judge(
        "preference",
        "          mode: pairwise\n          question: ${var.question}\n          against: An older answer.\n",
    );
    assert_eq!(found(&project(JUDGES, &tests(&both), &[])), []);
}

#[test]
fn samples_outside_one_to_thirty_two_are_v2218() {
    for samples in ["0", "33"] {
        let found = one(&project(JUDGES, &tests(&judge("coherence", &format!("          samples: {samples}\n"))), &[]));
        assert_eq!((found.code, found.message), (Code::V2218, format!("`samples` is from 1 to 32, found `{samples}`")));
    }
    assert_eq!(found(&project(JUDGES, &tests(&judge("coherence", "          samples: 32\n")), &[])), []);
}

const TONE: &str = "\
name: Support tone
output: {kind: passFail}
system: You grade replies from a support assistant for tone.
criteria: Pass when the reply is polite; fail when it is curt.
";

#[test]
fn a_project_rubric_is_read_from_its_file_and_carried_by_the_program() {
    let compiled = project(JUDGES, &tests(&judge("supportTone", "")), &[("rubrics/support-tone.yaml", TONE)]);
    assert_eq!(found(&compiled), []);
    let program = compiled.program.unwrap();
    let tone = &program.rubrics[&RubricId::new("supportTone")];
    assert_eq!((tone.name.as_deref(), tone.preset), (Some("Support tone"), false));
}

#[test]
fn a_rubric_file_listed_but_not_given_is_wanted_and_not_yet_checked() {
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/judges/judges.api.yaml", JUDGES),
        file("services/assistant/assistant.api.yaml", ASSISTANT),
        file("services/assistant/answers.test.yaml", &tests(&judge("supportTone", ""))),
    ];
    let assets: BTreeSet<SourcePath> = [SourcePath::new("rubrics/support-tone.yaml").unwrap()].into();
    let compiled = crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() });
    assert_eq!(found(&compiled), []);
    let wanted: Vec<_> = compiled.data_wanted.iter().map(|wanted| wanted.path.as_str()).collect();
    assert_eq!(wanted, ["rubrics/support-tone.yaml"]);
}

#[test]
fn a_rubric_file_that_does_not_read_or_takes_a_preset_s_id_is_v2220() {
    let broken = TONE.replace("kind: passFail", "kind: stars");
    let found = found(&project(JUDGES, &tests(&judge("supportTone", "")), &[("rubrics/support-tone.yaml", &broken)]));
    assert_eq!(found.iter().map(|(code, _)| *code).collect::<Vec<_>>(), [Code::V2220], "{found:?}");
    let clash = one(&project(JUDGES, &tests(&judge("coherence", "")), &[("rubrics/coherence.yaml", TONE)]));
    assert_eq!(
        (clash.code, clash.message.as_str()),
        (Code::V2220, "the rubric `rubrics/coherence.yaml` takes the ID of the preset `coherence`")
    );
}

#[test]
fn prompt_outside_a_model_score_s_api_is_v2221() {
    let entry = judge("coherence", "");
    let in_test = tests(&entry).replace("{question: How long do refunds take?}", "{question: \"${prompt.user}\"}");
    let found = one(&project(JUDGES, &in_test, &[]));
    assert_eq!((found.code, found.primary.span.start.line), (Code::V2221, 4));
    let unnamed = one(&project(&format!("{JUDGES}{SMALL}"), &tests(&entry), &[]));
    assert_eq!(
        (unnamed.code, unnamed.message.as_str()),
        (Code::V2221, "`prompt` is read in an api no model score names")
    );
}

#[test]
fn a_step_that_calls_a_model_score_s_api_is_v2221() {
    let calling = format!("{}  - id: asksTheJudge\n    call: judges#strict\n", tests(&judge("coherence", "")));
    let found = one(&project(JUDGES, &calling, &[]));
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V2221, "`judges#strict` is the api of a `judge` score, which only it calls")
    );
}

#[test]
fn a_judge_that_sends_the_model_under_test_to_its_host_is_v4025() {
    let judges =
        JUDGES.replace("https://api.openai.com", "https://llm.acme.test").replace("gpt-4.1-mini-2025-04-14", "o3-mini");
    let compiled = project(&judges, &tests(&judge("coherence", "")), &[]);
    let found = one(&compiled);
    assert_eq!(
        (found.code, found.message.as_str()),
        (Code::V4025, "the judge sends `o3-mini` to `llm.acme.test`, as the api it scores does")
    );
    assert!(compiled.program.is_some() && found.fixes.is_empty());
    let other_host = JUDGES.replace("gpt-4.1-mini-2025-04-14", "o3-mini");
    let elsewhere = project(&other_host, &tests(&judge("coherence", "")), &[]);
    assert_eq!(elsewhere.diagnostics.iter().count(), 0, "{:?}", elsewhere.diagnostics);
}

#[test]
fn a_judge_entry_keeps_its_inputs_criteria_and_samples_as_settings() {
    let more = "          mode: reference\n          question: ${var.question}\n          contexts: ${response.body.sources}\n          reference: Refunds take 5 to 7 working days.\n          criteria: Names the card the refund goes to.\n          samples: 3\n          logprobs: true\n          threshold: 0.66\n";
    let compiled = project(JUDGES, &tests(&judge("correctness", more)), &[]);
    assert_eq!(found(&compiled), []);
    let spec = spec(&compiled.program.unwrap());
    let keys = ["mode", "question", "contexts", "reference", "criteria", "samples", "logprobs"];
    assert_eq!(spec.config.keys().collect::<Vec<_>>(), keys);
    assert!(spec.gates());
}

/// A rubric that reads the whole conversation (D1475).
const REMEMBERS: &str = "\
name: Remembers
needs: [conversation]
output: {kind: passFail}
system: You grade whether an assistant keeps track of what it was told.
criteria: Pass when the assistant never asks again for a detail the user already gave.
";

#[test]
fn a_rubric_that_needs_the_conversation_takes_the_answer_s_messages_unless_the_api_has_no_ai_block() {
    let rubric = [("rubrics/remembers.yaml", REMEMBERS)];
    assert_eq!(found(&project(JUDGES, &tests(&judge("remembers", "")), &rubric)), []);
    let plain = "baseUrl: https://llm.acme.test\napis:\n  - id: ask\n    method: POST\n    path: /chat\n";
    let calls = tests(&judge("remembers", "          of: ${response.body}\n")).replace("assistant#ask", "plain#ask");
    let files = [rubric[0], ("services/plain/plain.api.yaml", plain)];
    let missing = one(&project(JUDGES, &calls, &files));
    assert_eq!(
        (missing.code, missing.message.as_str()),
        (Code::V2220, "the rubric `remembers` needs `conversation`, which the entry does not give")
    );
    assert_eq!(fixes(&missing), ["conversation: ${var.conversation}\n          "]);
    let given = calls.replace("          of:", "          conversation: ${response.body.messages}\n          of:");
    assert_eq!(found(&project(JUDGES, &given, &files)), []);
}
