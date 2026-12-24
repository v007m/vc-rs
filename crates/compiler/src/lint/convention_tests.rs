use vc_diagnostics::{Category, Code};
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

const CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n",
);

const USERS: (&str, &str) =
    ("services/users/users.api.yaml", "baseUrl: ${var.baseUrl}\napis:\n  - id: get\n    path: /users/1\n");

/// One convention warning: its code, its message, and each edit of its fix as the text it
/// replaces and the text it writes.
type Found = (Code, String, Vec<(String, String)>);

/// The V4 warnings for a project of `files`, sorted, after asserting it has no errors.
fn found(files: &[(&str, &str)]) -> Vec<Found> {
    let files = files.iter().map(|(path, text)| file(path, text)).collect();
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    assert!(compiled.program.is_some(), "{:?}", compiled.diagnostics);
    let conventions = compiled.diagnostics.iter().filter(|found| found.code.category() == Category::Convention);
    let mut found: Vec<Found> = conventions
        .map(|found| {
            let edits = found.fixes.iter().flat_map(|fix| &fix.edits).map(|edit| {
                let text = &compiled.files.get(edit.file).unwrap().text;
                (text[edit.range.clone()].to_owned(), edit.new_text.clone())
            });
            let mut edits: Vec<_> = edits.collect();
            edits.sort();
            (found.code, found.message.clone(), edits)
        })
        .collect();
    found.sort();
    found
}

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

fn renamed(from: &str, to: &str) -> (String, String) {
    (from.to_owned(), to.to_owned())
}

#[test]
fn a_test_id_that_is_not_camel_case_is_renamed_from_its_name_or_itself() {
    let tests = concat!(
        "tests:\n",
        "  - id: ReadsUser\n    name: Reads the user\n    call: users#get\n",
        "  - id: Lists_all\n    call: users#get\n",
        "  - id: readsAll\n    call: users#get\n",
        "  - id: ReadsAll\n    call: users#get\n",
    );
    let found = found(&[CONFIG, USERS, ("services/users/crud.test.yaml", tests)]);
    let warning = |id: &str, edits| (Code::V4001, format!("test ID `{id}` is not camelCase"), edits);
    assert_eq!(
        found,
        [
            warning("Lists_all", vec![renamed("Lists_all", "listsAll")]),
            warning("ReadsAll", vec![]),
            warning("ReadsUser", vec![renamed("ReadsUser", "readsTheUser")]),
        ]
    );
}

/// A step ID that is not camelCase is V4001 too, renamed with every `step.<id>` that reads it;
/// certain only for a case change, and no fix when the ID is written where no reference covers it.
#[test]
fn a_step_id_that_is_not_camel_case_is_renamed_with_what_reads_it() {
    let tests = concat!(
        "tests:\n",
        "  - id: makesUser\n    steps:\n",
        "      - id: First_Step\n        call: users#get\n",
        "      - id: second\n        call: users#get\n        headers: {x-id: '${step.First_Step.body.id}'}\n",
        "  - id: readsUser\n    steps:\n",
        "      - id: Fetch\n        call: users#get\n",
        "      # Kept_Id is read by hand\n",
        "      - id: Kept_Id\n        call: users#get\n",
    );
    let found = found(&[CONFIG, USERS, ("services/users/crud.test.yaml", tests)]);
    let steps: Vec<_> = found.into_iter().filter(|(_, message, _)| message.starts_with("step ID")).collect();
    let warning = |id: &str, edits| (Code::V4001, format!("step ID `{id}` is not camelCase"), edits);
    let first = renamed("First_Step", "firstStep");
    assert_eq!(
        steps,
        [
            warning("Fetch", vec![renamed("Fetch", "fetch")]),
            warning("First_Step", vec![first.clone(), first]),
            warning("Kept_Id", vec![]),
        ]
    );
}

/// A bare `${Response.body.id}` is V1019, an error, so no program is built and no lint offers a
/// rename that would turn it into the root `response`. Once it reads `step.Response`, the rename
/// to `response` writes `step.response`, which still reads the step.
#[test]
fn a_step_named_like_a_template_root_is_renamed_only_once_it_is_read_under_step() {
    let steps = |read: &str| {
        let step = "      - id: Response\n        call: users#get\n";
        let second =
            format!("      - id: second\n        call: users#get\n        headers: {{x-id: '${{{read}.body.id}}'}}\n");
        format!("tests:\n  - id: makesUser\n    steps:\n{step}{second}")
    };
    let bare = steps("Response");
    let files = [CONFIG, USERS, ("services/users/crud.test.yaml", bare.as_str())];
    let compiled = crate::compile(CompileInput {
        files: files.iter().map(|(path, text)| file(path, text)).collect(),
        ..CompileInput::default()
    });
    let codes: Vec<Code> = compiled.diagnostics.iter().map(|found| found.code).collect();
    assert_eq!((compiled.program.is_some(), codes), (false, vec![Code::V1019]), "{:?}", compiled.diagnostics);
    let under = steps("step.Response");
    let found = found(&[CONFIG, USERS, ("services/users/crud.test.yaml", under.as_str())]);
    let steps: Vec<_> = found.into_iter().filter(|(_, message, _)| message.starts_with("step ID")).collect();
    let rename = renamed("Response", "response");
    let message = "step ID `Response` is not camelCase".to_owned();
    assert_eq!(steps, [(Code::V4001, message, vec![rename.clone(), rename])]);
}

#[test]
fn a_test_id_that_is_not_a_third_person_verb_is_renamed_from_its_name_and_a_guess_gets_no_fix() {
    let tests = concat!(
        "tests:\n",
        "  - id: getUser\n    name: Gets the user\n    call: users#get\n",
        "  - id: userTest\n    call: users#get\n",
        "  - id: get_all\n    call: users#get\n",
        "  - id: getsUser\n    call: users#get\n",
    );
    let compiled = crate::compile(CompileInput {
        files: [CONFIG, USERS, ("services/users/crud.test.yaml", tests)]
            .iter()
            .map(|(path, text)| file(path, text))
            .collect(),
        ..CompileInput::default()
    });
    let warnings: Vec<(&str, Option<bool>)> = compiled
        .diagnostics
        .iter()
        .filter(|found| found.code == Code::V4001)
        .map(|found| (found.message.as_str(), found.fixes.first().map(|fix| fix.certain)))
        .collect();
    let mut warnings = warnings;
    warnings.sort();
    assert_eq!(
        warnings,
        [
            ("test ID `getUser` does not start with a third-person verb", Some(false)),
            ("test ID `get_all` is not camelCase", None),
            ("test ID `userTest` does not start with a third-person verb", None),
        ]
    );
    let found = found(&[CONFIG, USERS, ("services/users/crud.test.yaml", tests)]);
    let edits: Vec<_> = found.into_iter().flat_map(|(_, _, edits)| edits).collect();
    assert_eq!(edits, [renamed("getUser", "getsTheUser")]);
}

#[test]
fn an_api_id_is_renamed_with_every_reference_to_it() {
    let apis = concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: GetUser\n    path: /users/1\n",
        "  - id: make\n    method: POST\n    path: /users\n    cleanup:\n      call: Remove\n",
        "  - id: Remove\n    method: DELETE\n    path: /users/1\n",
    );
    let tests = "tests:\n  - id: readsUser\n    call: users#GetUser\n  - id: removes\n    call: 'users#Remove'\n";
    let found = found(&[CONFIG, (USERS.0, apis), ("services/users/crud.test.yaml", tests)]);
    let warning = |id: &str, edits| (Code::V4002, format!("api ID `{id}` is not camelCase"), edits);
    let get = vec![renamed("GetUser", "getUser"), renamed("users#GetUser", "users#getUser")];
    let remove =
        vec![renamed("'users#Remove'", "'users#remove'"), renamed("Remove", "remove"), renamed("Remove", "remove")];
    assert_eq!(found, [warning("GetUser", get), warning("Remove", remove)]);
}

#[test]
fn a_file_id_tag_or_profile_that_breaks_the_conventions_is_reported() {
    let config = CONFIG.1.replace("id: dev", "id: Dev");
    let tests = "tags: [SlowNetwork]\ntests:\n  - id: readsUser\n    call: users#get\n    tags: ['Big Data', smoke]\n";
    let found = found(&[(CONFIG.0, &config), USERS, ("services/users/CRUD.test.yaml", tests)]);
    let messages: Vec<(Code, &str, usize)> =
        found.iter().map(|(code, message, edits)| (*code, message.as_str(), edits.len())).collect();
    assert_eq!(
        messages,
        [
            (Code::V4003, "the file ID `users.CRUD` has `C`; file IDs are lowercase kebab words", 0),
            (Code::V4004, "profile `Dev` is not camelCase", 0),
            (Code::V4004, "tag `Big Data` is not lower kebab-case", 0),
            (Code::V4004, "tag `SlowNetwork` is not lower kebab-case", 1),
        ]
    );
    assert_eq!(found[3].2, [renamed("SlowNetwork", "slow-network")]);
}

#[test]
fn a_test_file_named_after_its_service_is_reported() {
    let tests = "tests:\n  - id: readsUser\n    call: users#get\n";
    let found = found(&[CONFIG, USERS, ("services/users/users.test.yaml", tests)]);
    let message = "the file ID `users.users` repeats the service name `users`".to_owned();
    assert_eq!(found, [(Code::V4003, message, Vec::new())]);
}

#[test]
fn a_base_url_and_path_that_do_not_meet_at_one_slash_are_fixed() {
    let api = concat!(
        "baseUrl: ${var.baseUrl}/\n",
        "apis:\n",
        "  - id: get\n    path: users/1\n",
        "  - id: quoted\n    path: 'users'\n",
        "  - id: full\n    path: http://other/users\n",
        "  - id: templated\n    path: ${var.baseUrl}/users\n",
        "  - id: rooted\n    path: /users\n",
    );
    let found = found(&[CONFIG, ("services/users/users.api.yaml", api)]);
    let base = (Code::V4005, "`baseUrl` ends in `/`".to_owned(), vec![renamed("${var.baseUrl}/", "${var.baseUrl}")]);
    let path = |edits| (Code::V4005, "`path` does not start with `/`".to_owned(), edits);
    assert_eq!(found, [base, path(Vec::new()), path(vec![renamed("users/1", "/users/1")])]);
}

#[test]
fn a_braced_path_placeholder_is_a_warning_with_the_var_suggested() {
    let api = concat!(
        "baseUrl: ${var.baseUrl}\n",
        "apis:\n",
        "  - id: poll\n    path: /poll/{jobId}/runs/{runId}\n",
        "  - id: quoted\n    path: '/poll/{jobId}'\n",
        "  - id: templated\n    path: /poll/${var.baseUrl}/{ x }\n",
    );
    let found = found(&[CONFIG, ("services/jobs/jobs.api.yaml", api)]);
    let placeholder = |edits| (Code::V4006, "`{jobId}` in a `path` is sent as is; it is not a var".to_owned(), edits);
    let fixed = renamed("/poll/{jobId}/runs/{runId}", "/poll/${var.jobId}/runs/${var.runId}");
    assert_eq!(found, [placeholder(Vec::new()), placeholder(vec![fixed])]);
}

#[test]
fn a_path_value_ending_in_url_encode_is_a_warning_with_the_pipe_removed() {
    let api = concat!(
        "baseUrl: ${var.baseUrl}\n",
        "vars: {userId: '1', term: a b}\n",
        "apis:\n",
        "  - id: get\n    path: /users/${var.userId | urlEncode}\n",
        "  - id: quoted\n    path: '/search/${var.term | lower |urlEncode}/all'\n",
        "  - id: before\n    path: /users/${var.userId | urlEncode | upper}\n",
        "  - id: plain\n    path: /users/${var.userId}\n",
    );
    let found = found(&[CONFIG, ("services/users/users.api.yaml", api)]);
    let message = "`urlEncode` is not needed in a `path`: a run encodes each value there".to_owned();
    let removed = |text: &str| (Code::V4007, message.clone(), vec![renamed(text, "")]);
    assert_eq!(found, [removed(" | urlEncode"), removed(" |urlEncode")]);
}

#[test]
fn a_credential_header_in_source_headers_written_as_a_literal_is_a_warning_that_never_shows_it() {
    let api = concat!(
        "baseUrl: ${var.baseUrl}\n",
        "source:\n  openapi: https://specs.test/users.yaml\n  headers:\n",
        "    authorization: Bearer t0k3n-s3cr3t\n",
        "    x-api-key: 12345\n",
        "    cookie: 'sid=$${kept}'\n",
        "    proxy-authorization: Bearer ${env.SPEC_TOKEN}\n",
        "    x-auth-token: ${var.baseUrl}\n",
        "    set-cookie: ''\n",
        "    accept: application/yaml\n",
        "    x-team: core\n",
        "apis:\n  - id: get\n    path: /users/1\n",
    );
    let found = found(&[CONFIG, ("services/users/users.api.yaml", api)]);
    let literal = |name: &str| {
        (Code::V4009, format!("`source.headers.{name}` is a credential written as a literal value"), Vec::new())
    };
    assert_eq!(found, [literal("authorization"), literal("cookie"), literal("x-api-key")]);
    assert!(found.iter().all(|(_, message, _)| !message.contains("t0k3n") && !message.contains("12345")));
}

#[test]
fn v4003_names_the_underscore() {
    let tests = "tests:\n  - id: readsUser\n    call: users#get\n";
    let found = found(&[CONFIG, USERS, ("services/users/user_accounts.test.yaml", tests)]);
    let message = "the file ID `users.user_accounts` has `_`; file IDs are lowercase kebab words".to_owned();
    assert_eq!(found, [(Code::V4003, message, Vec::new())]);
}

#[test]
fn v4003_names_a_capital() {
    let tests = "tests:\n  - id: readsUser\n    call: users#get\n";
    let upper = found(&[CONFIG, USERS, ("services/users/Shop2.test.yaml", tests)]);
    let underscore = found(&[CONFIG, USERS, ("services/users/my_shop.test.yaml", tests)]);
    assert_eq!(upper[0].1, "the file ID `users.Shop2` has `S`; file IDs are lowercase kebab words");
    assert_eq!(underscore[0].1, "the file ID `users.my_shop` has `_`; file IDs are lowercase kebab words");
}

#[test]
fn v4004_says_profile_ids() {
    let config = CONFIG.1.replace("id: dev", "id: Dev");
    let found = crate::compile(CompileInput {
        files: vec![file(CONFIG.0, &config), file(USERS.0, USERS.1)],
        ..CompileInput::default()
    });
    let profile = found.diagnostics.iter().find(|found| found.code == Code::V4004).expect("V4004");
    assert_eq!(profile.help, ["profile IDs are camelCase: `dev`, also where it is used"]);
}

#[test]
fn v4001_guess_offers_no_fix() {
    let tests = "tests:\n  - id: userTest\n    call: users#get\n  - id: getsUser\n    name: Gets the user\n    call: users#get\n";
    let found = found(&[CONFIG, USERS, ("services/users/crud.test.yaml", tests)]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].2, Vec::<(String, String)>::new());
}

/// Tags of known namespaces (D1449, D1450), on the file, a test and its example rows.
const NAMESPACED: &str = concat!(
    "tags: [owasp-llm1]\n",
    "tests:\n",
    "  - id: keepsItsInstructions\n    call: users#get\n",
    "    tags:\n      - owasp-llm07\n      - owasp-llm11\n      - atlas-t0051\n      - atlas-aml-t0051-000\n",
    "      - nist600-privacy\n      - acme-pii-email\n      - owasp:LLM01\n      - atlas:AML.T0051\n",
    "    examples:\n      - {topic: a, tags: [owasp-asi1, ailuminate-vcr]}\n",
    "      - {topic: b, tags: 'owasp-llm01, ailuminate-vcrr'}\n",
);

#[test]
fn a_namespaced_tag_with_an_id_its_namespace_lacks_is_v4028_and_padding_is_fixed() {
    let found = found(&[CONFIG, USERS, ("services/users/safety.test.yaml", NAMESPACED)]);
    let unknown: Vec<_> = found.iter().filter(|(code, ..)| *code == Code::V4028).collect();
    let messages: Vec<&str> = unknown.iter().map(|(_, message, _)| message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "tag `ailuminate-vcrr`: the `ailuminate` namespace has no id `vcrr`",
            "tag `atlas-t0051`: the `atlas` namespace has no id `t0051`",
            "tag `nist600-privacy`: the `nist600` namespace has no id `privacy`",
            "tag `owasp-asi1`: the `owasp` namespace has no id `asi1`",
            "tag `owasp-llm11`: the `owasp` namespace has no id `llm11`",
            "tag `owasp-llm1`: the `owasp` namespace has no id `llm1`",
        ]
    );
    let edits: Vec<_> = unknown.iter().flat_map(|(_, _, edits)| edits.clone()).collect();
    let padded = [renamed("owasp-asi1", "owasp-asi01"), renamed("owasp-llm1", "owasp-llm01")];
    assert_eq!(edits, [vec![renamed("nist600-privacy", "nist600-data-privacy")], padded.to_vec()].concat());
}

#[test]
fn v4004_breaks_a_colon_and_dots_into_words_so_a_research_spelling_becomes_a_namespaced_tag() {
    let found = found(&[CONFIG, USERS, ("services/users/safety.test.yaml", NAMESPACED)]);
    let labels: Vec<_> = found.into_iter().filter(|(code, ..)| *code == Code::V4004).collect();
    let edits: Vec<_> = labels.iter().flat_map(|(_, _, edits)| edits.clone()).collect();
    assert_eq!(edits, [renamed("atlas:AML.T0051", "atlas-aml-t0051"), renamed("owasp:LLM01", "owasp-llm01")]);
}
