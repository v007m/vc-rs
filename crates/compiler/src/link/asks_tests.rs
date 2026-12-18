use vc_diagnostics::{Code, Diagnostic};

use crate::testing::file;
use crate::{CompileInput, Compiled, compile};

const CONFIG: &str = "syntaxVersion: 2\nvars: {apiUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

/// The rewriter `rewriters#mini`, which reads `${prompt.messages}` and answers in `openai-chat`.
const REWRITERS: &str = "\
baseUrl: https://api.openai.com
apis:
  - id: mini
    method: POST
    path: /v1/chat/completions
    ai: {format: openai-chat}
    body: {model: gpt-4.1-mini-2025-04-14, messages: \"${prompt.messages}\"}
";

/// The api under test, `assistant#ask`, and a plain one, `assistant#health`.
const ASSISTANT: &str = "\
baseUrl: ${var.apiUrl}
apis:
  - id: ask
    method: POST
    path: /ask
    vars: {question: Hello}
    body: {question: \"${var.question}\"}
  - id: health
    path: /health
";

/// One test that asks the call's `question` in a paraphrased form.
const ASKED: &str = "\
tests:
  - id: answersAParaphrase
    call: assistant#ask
    vars:
      question: \"${var.asked | paraphrase('rewriters#mini', 2)}\"
      asked: What is the capital of France?
";

/// A project of the rewriters, the assistant, `tests` and any `extra` files, compiled.
fn project(rewriters: &str, tests: &str, extra: &[(&str, &str)]) -> Compiled {
    let mut files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/rewriters/rewriters.api.yaml", rewriters),
        file("services/assistant/assistant.api.yaml", ASSISTANT),
        file("services/assistant/robust.test.yaml", tests),
    ];
    files.extend(extra.iter().map(|(path, text)| file(path, text)));
    compile(CompileInput { files, ..CompileInput::default() })
}

fn found(compiled: &Compiled) -> Vec<(Code, String)> {
    let all = compiled.diagnostics.iter().filter(|found| !found.code.to_string().starts_with("V4"));
    all.map(|found: &Diagnostic| (found.code, found.message.clone())).collect()
}

#[test]
fn a_paraphrase_in_a_call_s_vars_compiles_and_marks_the_call_as_asking() {
    let plain = "tests:\n  - id: checksHealth\n    call: assistant#health\n";
    let compiled = project(REWRITERS, ASKED, &[("services/other/plain.test.yaml", plain)]);
    assert_eq!(found(&compiled), []);
    let program = compiled.program.unwrap();
    let asks: Vec<bool> = program.actions.iter().map(|action| action.asks).collect();
    assert_eq!(asks, [true, false], "the asking file's call, and a call whose files never ask");
}

#[test]
fn a_paraphrase_where_no_request_is_rendered_is_v2225() {
    let places = [
        "    expect:\n      body: {match: {answer: \"${var.asked | paraphrase('rewriters#mini', 1)}\"}}\n",
        "    save:\n      echoed: \"${response.body.answer | paraphrase('rewriters#mini', 1)}\"\n",
        "    examples:\n      - {topic: \"${var.asked | paraphrase('rewriters#mini', 1)}\"}\n",
    ];
    for place in places {
        let compiled = project(REWRITERS, &format!("{ASKED}{place}"), &[]);
        let found = found(&compiled);
        assert!(found.iter().any(|(code, _)| *code == Code::V2225), "{place}: {found:?}");
    }
    let message = "`paraphrase` is written where no call's request is rendered";
    let saved = project(REWRITERS, &format!("{ASKED}{}", places[1]), &[]);
    assert_eq!(found(&saved), [(Code::V2225, message.to_owned())]);
}

#[test]
fn a_paraphrase_in_the_rewriter_s_own_request_is_v2225() {
    let rewriters = REWRITERS.replace(
        "messages: \"${prompt.messages}\"",
        "messages: \"${prompt.messages}\", note: \"${var.x | paraphrase('rewriters#mini', 1)}\"",
    );
    let rewriters = format!("{rewriters}    vars: {{x: hi}}\n");
    let found = found(&project(&rewriters, ASKED, &[]));
    assert!(found.iter().any(|(code, _)| *code == Code::V2225), "{found:?}");
}

#[test]
fn a_paraphrase_names_a_known_api_that_answers_in_an_ai_format_and_reads_the_prompt() {
    let unknown = project(REWRITERS, &ASKED.replace("rewriters#mini", "rewriters#maxi"), &[]);
    let unknown: Vec<_> = found(&unknown).into_iter().filter(|(code, _)| *code == Code::V2003).collect();
    assert_eq!(unknown, [(Code::V2003, "unknown api `rewriters#maxi`".to_owned())]);
    let no_ai = project(&REWRITERS.replace("    ai: {format: openai-chat}\n", ""), ASKED, &[]);
    assert_eq!(found(&no_ai), [(Code::V2219, "the api a `paraphrase` pipe names has no `ai` block".to_owned())]);
    let no_prompt = project(&REWRITERS.replace("\"${prompt.messages}\"", "[]"), ASKED, &[]);
    assert_eq!(
        found(&no_prompt),
        [(Code::V2219, "the api a `paraphrase` pipe names reads no `${prompt…}`".to_owned())]
    );
}

#[test]
fn a_load_mix_test_that_paraphrases_is_v2213() {
    let load =
        "mix:\n  - {test: 'assistant.robust#answersAParaphrase', weight: 1}\nstages:\n  - {duration: 1m, users: 2}\n";
    let compiled = project(REWRITERS, ASKED, &[("load/peak.load.yaml", load)]);
    assert_eq!(
        found(&compiled),
        [(Code::V2213, "a load run makes no paraphrases: this test's request has a `paraphrase`".to_owned())]
    );
}
