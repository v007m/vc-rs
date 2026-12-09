use vc_diagnostics::{Category, Code, Diagnostic, Stage};
use vc_model::{ContentHash, FileKind, SourceFile, SourcePath};

use super::project;
use crate::CompileInput;

const CONFIG: &str =
    "syntaxVersion: 2\nproject: shop\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n";

const APIS: &str = "baseUrl: ${var.baseUrl}\napis:\n  - id: get\n    path: /users/1\n  - id: make\n    method: POST\n    path: /users\n    save: {id: '${response.body.id}'}\n  - id: put\n    method: PUT\n    path: /users/${var.id}\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// Every diagnostic but the lifecycle lints, for a project with `config`, `apis` and the test
/// file `tests`.
fn diagnostics(config: &str, apis: &str, tests: &str) -> Vec<Diagnostic> {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/users/users.api.yaml", apis),
        file("services/users/crud.test.yaml", tests),
    ];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().filter(|found| found.code.category() != Category::Lifecycle).cloned().collect()
}

/// Each diagnostic's code and line, in order.
fn found(tests: &str) -> Vec<(Code, u32)> {
    let mut found: Vec<_> =
        diagnostics(CONFIG, APIS, tests).iter().map(|found| (found.code, found.primary.span.start.line)).collect();
    found.sort_by_key(|(code, line)| (*line, *code));
    found
}

fn tests(body: &str) -> String {
    format!("tests:\n{body}")
}

#[test]
fn a_save_sets_its_name_for_the_steps_after_it() {
    let text = tests(concat!(
        "  - id: makes\n    call: users#make\n",
        "  - id: putsMade\n    steps:\n      - call: users#make\n      - call: users#put\n",
        "  - id: putsSaved\n    steps:\n      - call: users#get\n        save: {id: '${response.body.id}'}\n",
        "      - call: users#put\n",
        "  - id: putsReused\n    steps:\n      - test: makes\n      - call: users#put\n",
    ));
    assert_eq!(found(&text), []);
    assert_eq!(found(&tests("  - id: putsAlone\n    call: users#put\n")), [(Code::V2101, 11)]);
}

#[test]
fn an_unset_var_in_an_api_names_every_call_that_reaches_it_once() {
    let text = tests(concat!(
        "  - id: putsOnce\n    call: users#put\n",
        "  - id: putsTwice\n    call: users#put\n",
        "  - id: putsSet\n    call: users#put\n    vars: {id: u1}\n",
    ));
    let found = diagnostics(CONFIG, APIS, &text);
    assert_eq!(found.iter().map(|found| found.code).collect::<Vec<_>>(), [Code::V2101]);
    let sites: Vec<_> = found[0].secondary.iter().map(|site| (site.span.start.line, site.text.as_str())).collect();
    assert_eq!(sites, [(3, "called from here"), (5, "called from here")]);
}

#[test]
fn a_step_id_can_be_read_after_that_step_runs() {
    let text = tests(
        "  - id: putsFetched\n    steps:\n      - id: fetch\n        call: users#get\n      - call: users#put\n        vars: {id: '${step.fetch.body.id}'}\n",
    );
    assert_eq!(found(&text), []);
}

#[test]
fn a_step_id_read_without_the_step_root_is_v1019_with_a_certain_fix() {
    let text = tests(
        "  - id: putsFetched\n    steps:\n      - id: fetch\n        call: users#get\n      - call: users#put\n        vars: {id: '${fetch.body.id}'}\n",
    );
    assert_eq!(found(&text), [(Code::V1019, 7)]);
    let compiled = diagnostics(CONFIG, APIS, &text);
    let old = compiled.iter().find(|found| found.code == Code::V1019).unwrap();
    let [fix] = &old.fixes[..] else { panic!("one fix: {old:?}") };
    assert!(fix.certain);
    assert_eq!(fix.edits[0].new_text, "step.fetch");
}

#[test]
fn an_action_id_that_looks_like_a_root_word_is_fine() {
    let text = tests(
        "  - id: getsRoot\n    steps:\n      - id: response\n        call: users#get\n      - id: var\n        call: users#put\n        vars: {id: '${step.response.body.id}'}\n",
    );
    assert_eq!(found(&text), []);
}

#[test]
fn a_cache_verify_reads_what_its_action_saved() {
    let check = "    cache:\n      for: 1h\n      verify:\n        call: users#put\n";
    let shared =
        format!("beforeAll:\n  - id: made\n    call: users#make\n{check}        vars: {{id: '${{var.made.id}}'}}\n");
    let gets = tests("  - id: gets\n    call: users#get\n");
    assert_eq!(found(&format!("{shared}{gets}")), []);
    assert_eq!(found(&format!("beforeEach:\n  - call: users#make\n{check}{gets}")), []);
    assert_eq!(found(&format!("beforeEach:\n  - call: users#get\n{check}{gets}")), [(Code::V2101, 11)]);
}

#[test]
fn pipes_are_checked_against_the_type_every_definition_agrees_on() {
    let text = format!(
        "vars: {{on: true, map: {{a: 1}}, text: abc, copy: '${{var.on}}', n: 1}}\n{}",
        tests(concat!(
            "  - id: pipes\n    call: users#get\n    vars: {n: 2, id: 1}\n    headers:\n",
            "      x-on: '${var.on | upper}'\n",
            "      x-map: '${var.map | upper}'\n",
            "      x-text: '${var.text | shuffle}'\n",
            "      x-copy: '${var.copy | shuffle}'\n",
            "      x-n: '${var.n | upper}'\n",
            "      x-a: '${var.map.a | upper}'\n",
        ))
    );
    assert_eq!(found(&text), [(Code::V2304, 7), (Code::V2304, 8), (Code::V2304, 9), (Code::V2304, 11)]);
}

/// The label of the one diagnostic for `tests` under `config`.
fn label(config: &str, tests: &str) -> String {
    let [found] = &diagnostics(config, APIS, tests)[..] else { panic!("one diagnostic") };
    found.primary.text.clone()
}

#[test]
fn an_unset_var_names_the_profiles_that_miss_it() {
    let three = format!("{CONFIG}  - id: qa\n  - id: ci\n");
    let text = format!(
        "profiles:\n  - profile: dev\n    vars: {{x: 1}}\n{}",
        tests("  - id: a\n    call: users#get\n    headers: {x-x: '${var.x}'}\n")
    );
    assert_eq!(label(&three, &text), "no level sets `x` for the profiles `qa` and `ci`");
    let unset = tests("  - id: a\n    call: users#get\n    headers: {x-y: '${var.y}'}\n");
    assert_eq!(label(CONFIG, &unset), "no level sets `y` for the profile `dev`");
    let two = format!("{CONFIG}  - id: qa\n");
    assert_eq!(label(&two, &unset), "no level sets `y` for any profile");
}

#[test]
fn vars_in_expected_matchers_are_checked() {
    let text = tests(
        "  - id: a\n    call: users#get\n    expect:\n      headers:\n        x-a: '${var.one}'\n        x-b: {$contains: '${var.two}'}\n",
    );
    assert_eq!(found(&text), [(Code::V2101, 6), (Code::V2101, 7)]);
}

#[test]
fn an_unset_var_read_through_default_is_not_reported_but_through_another_pipe_is() {
    let header = |pipe: &str| {
        tests(&format!("  - id: getsNote\n    call: users#get\n    headers: {{x-note: \"${{var.note | {pipe}}}\"}}\n"))
    };
    assert_eq!(found(&header("default('none')")), []);
    assert_eq!(found(&header("lower")), [(Code::V2101, 4)]);
}

#[test]
fn a_flow_expiry_reads_what_its_steps_saved() {
    let flow = |expiry: &str| {
        format!(
            "{CONFIG}auth:\n  - id: login\n    type: flow\n    requests:\n      - id: token\n        method: POST\n        url: http://x/token\n        save: {{ttl: '${{response.body.ttl}}'}}\n    apply: {{headers: {{authorization: 'Bearer ${{var.ttl}}'}}}}\n    expiresIn: '${{var.{expiry}}}s'\n"
        )
    };
    let unset = |config: &str| {
        let calls = tests("  - id: a\n    call: users#get\n");
        diagnostics(config, APIS, &calls).iter().filter(|found| found.code == Code::V2101).count()
    };
    assert_eq!(unset(&flow("ttl")), 0);
    assert_eq!(unset(&flow("nope")), 1);
}

#[test]
fn an_auth_without_a_key_its_type_needs_is_reported_at_its_type() {
    let auth = |keys: &str| format!("{CONFIG}auth:\n  - id: partner\n    type: bearer\n{keys}");
    let missing = |config: &str| {
        let found = diagnostics(config, APIS, &tests("  - id: getsUser\n    call: users#get\n"));
        found.iter().map(|found| (found.code, found.primary.span.start.line, found.message.clone())).collect::<Vec<_>>()
    };
    assert_eq!(missing(&auth("")), [(Code::V1005, 9, "a `bearer` auth needs `token`".to_owned())]);
    assert_eq!(missing(&auth("    token: ${var.baseUrl}\n")), []);
}

#[test]
fn a_client_certificate_id_is_in_the_config_files_id_table() {
    let client = |id: &str| {
        format!(
            "{CONFIG}auth:\n  - id: partner\n    type: bearer\n    token: t\nhttp:\n  tls:\n    clients:\n      - id: {id}\n        pkcs12: certs/p.p12\n"
        )
    };
    let ids = |config: &str| {
        let found = diagnostics(config, APIS, &tests("  - id: getsUser\n    call: users#get\n"));
        found.iter().map(|found| (found.code, found.primary.span.start.line)).collect::<Vec<_>>()
    };
    assert_eq!(ids(&client("partnerCert")), []);
    assert_eq!(ids(&client("partner")), [(Code::V2001, 14)]);
    assert_eq!(ids(&client("none")), [(Code::V2006, 14)]);
    assert_eq!(ids(&client("secret")), []);
}

/// The new text of the fix for each diagnostic.
fn fixes(tests: &str) -> Vec<String> {
    let found = diagnostics(CONFIG, APIS, tests);
    found.iter().flat_map(|found| &found.fixes).flat_map(|fix| &fix.edits).map(|edit| edit.new_text.clone()).collect()
}

#[test]
fn a_close_id_is_offered_as_it_was_written() {
    let text = tests(
        "  - id: readsUser\n    call: users#get\n  - id: followsTheWholeChain\n    steps:\n      - test: readsUsr\n      - test: users.crud#readsUsr\n",
    );
    assert_eq!(fixes(&text), ["readsUser", "users.crud#readsUser"]);
}

#[test]
fn v2003_uses_backticks() {
    let found = diagnostics(CONFIG, APIS, &tests("  - id: callsIt\n    call: users#nope\n"));
    assert_eq!(found[0].message, "unknown api `users#nope`");
}

/// The help and the fixes' new text of the one V2003 that `call` raises with `apis`.
fn hinted(apis: &str, call: &str) -> (Vec<String>, Vec<String>) {
    let found = diagnostics(CONFIG, apis, &tests(&format!("  - id: callsIt\n    call: {call}\n")));
    assert_eq!(found.iter().map(|found| found.code).collect::<Vec<_>>(), [Code::V2003], "{found:?}");
    let fixes = found[0].fixes.iter().flat_map(|fix| &fix.edits).map(|edit| edit.new_text.clone());
    (found[0].help.clone(), fixes.collect())
}

/// Within the file a reference names, only the item IDs are compared, so the shared file ID
/// does not make `echo` look like a typo of `nah`. A whole-ID match into another file than the
/// one named is only offered.
#[test]
fn a_close_api_is_a_certain_fix_only_when_its_own_id_is_close() {
    let people = concat!(
        "baseUrl: ${var.baseUrl}\napis:\n",
        "  - id: listPeople\n    path: /people\n  - id: createPerson\n    method: POST\n    path: /people\n",
        "  - id: getPerson\n    path: /people/1\n  - id: echo\n    method: POST\n    path: /echo\n",
    );
    let (help, fixes) = hinted(people, "users#nah");
    assert_eq!(fixes, [] as [String; 0]);
    assert_eq!(help, ["check the file ID and the item's `id`; another file's item is `fileId#id`"]);
    assert_eq!(hinted(people, "users#getPersn").1, ["users#getPerson"]);
    assert_eq!(hinted(people, "usres#getPerson").1, ["users#getPerson"]);
    let (help, fixes) = hinted(APIS, "users#gut");
    assert_eq!(fixes, [] as [String; 0]);
    assert_eq!(help, ["did you mean one of `users#get`, `users#put`?"]);
    let (help, fixes) = hinted(APIS, "usersxyz#make");
    assert_eq!(
        (help, fixes),
        (vec!["did you mean `users#make`?".to_owned()], Vec::new()),
        "a named file is not swapped"
    );
}

/// With a second api file, a reference into a file that exists compares that file's items, not
/// the other file's.
#[test]
fn a_named_file_is_searched_even_beside_another_api_file() {
    let orders =
        file("services/orders/orders.api.yaml", "baseUrl: ${var.baseUrl}\napis:\n  - id: place\n    path: /o\n");
    let calls = tests("  - id: callsIt\n    call: users#gte\n");
    let files = vec![
        file("vibranium.config.yaml", CONFIG),
        file("services/users/users.api.yaml", APIS),
        orders,
        file("services/users/crud.test.yaml", &calls),
    ];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    let found: Vec<_> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2003).collect();
    let [unknown] = found.as_slice() else { panic!("one V2003, not {found:?}") };
    let replacements: Vec<&str> =
        unknown.fixes.iter().flat_map(|fix| &fix.edits).map(|edit| edit.new_text.as_str()).collect();
    assert_eq!(replacements, ["users#get"], "{:?}", unknown.help);
}

/// A V2003's help, and its fixes' new text.
type HelpAndFixes = (Vec<String>, Vec<String>);

/// Each V2003's help and fixes' new text, in line order, for a project of the users api and
/// `tests` (the file, then its text).
fn unknown_refs(tests: &[(&str, &str)]) -> Vec<HelpAndFixes> {
    let mut files = vec![file("vibranium.config.yaml", CONFIG), file("services/users/users.api.yaml", APIS)];
    files.extend(tests.iter().map(|(path, text)| file(path, text)));
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    let mut found: Vec<&Diagnostic> = compiled.diagnostics.iter().filter(|found| found.code == Code::V2003).collect();
    found.sort_by_key(|found| found.primary.span.start.line);
    let replacements = |found: &Diagnostic| -> Vec<String> {
        found.fixes.iter().flat_map(|fix| &fix.edits).map(|edit| edit.new_text.clone()).collect()
    };
    found.iter().map(|found| (found.help.clone(), replacements(found))).collect()
}

/// A named file is found across the whole project, not only beside the reference: in
/// `users.crud`, `users.admin#getsUser` means `users.admin#getsUsers`, not `users.crud#getsUser`.
/// When the named file has nothing close, the items of every file are compared, same-file ones
/// first; those are only offered, never a certain fix, since they change which item is called.
#[test]
fn a_named_file_is_searched_first_and_then_every_files_items() {
    let crud = tests(concat!(
        "  - id: getsUser\n    call: users#get\n  - id: removesUser\n    call: users#get\n",
        "  - id: chainsThem\n    steps:\n      - test: users.admin#getsUser\n",
        "      - test: users.crud#deletesUser\n      - test: users.admin#removesUsr\n",
    ));
    let admin = tests("  - id: getsUsers\n    call: users#get\n  - id: deletesUser\n    call: users#get\n");
    let audit = tests("  - id: removesUser\n    call: users#get\n");
    let found = unknown_refs(&[
        ("services/users/crud.test.yaml", &crud),
        ("services/users/admin.test.yaml", &admin),
        ("services/users/audit.test.yaml", &audit),
    ]);
    let none: Vec<String> = Vec::new();
    let expected = [
        (vec!["did you mean `users.admin#getsUsers`?".to_owned()], vec!["users.admin#getsUsers".to_owned()]),
        (vec!["did you mean `users.admin#deletesUser`?".to_owned()], none.clone()),
        (vec!["did you mean one of `users.crud#removesUser`, `users.audit#removesUser`?".to_owned()], none),
    ];
    assert_eq!(found, expected);
}

#[test]
fn references_into_a_file_that_could_not_be_read_are_not_reported() {
    let broken = format!("{APIS}    colour: red\n");
    let text = tests("  - id: a\n    call: users#nope\n");
    let codes: Vec<Code> = diagnostics(CONFIG, &broken, &text).iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V1004]);
    let codes: Vec<Code> = diagnostics(CONFIG, APIS, &text).iter().map(|found| found.code).collect();
    assert_eq!(codes, [Code::V2003]);
}

#[test]
fn a_file_id_drops_the_root_and_suffix_and_collapses_an_api_named_like_its_folder() {
    assert_eq!(project::file_id("services/users/users.api.yaml", FileKind::Api), "users");
    assert_eq!(project::file_id("services/users/admin.api.yaml", FileKind::Api), "users.admin");
    assert_eq!(project::file_id("services/users/users.test.yaml", FileKind::Test), "users.users");
    assert_eq!(
        project::file_id("services/payments/refunds/partial.test.yaml", FileKind::Test),
        "payments.refunds.partial"
    );
    assert_eq!(project::file_id("load/checkout.load.yaml", FileKind::Load), "checkout");
}

#[test]
fn report_formats_name_a_built_in_format_or_a_reporter_plugin() {
    let plugins = "plugins:\n  - id: acmeReport\n    source: path:report\n";
    let config = format!("{CONFIG}{plugins}reports:\n  formats: [junit, acmeReport, acmeReprt]\n");
    let test = tests("  - id: getsUser\n    call: users#get\n");
    let found = diagnostics(&config, APIS, &test);
    let [wrong] = found.as_slice() else { panic!("one diagnostic, not {found:?}") };
    assert_eq!(wrong.code, Code::V2302);
    assert_eq!(wrong.message, "expected one of `ctrf`, `junit`, `html` or a reporter plugin's ID, found `acmeReprt`");
    assert_eq!(wrong.help, ["did you mean `acmeReport`?"]);
    let unknown = format!("{CONFIG}{plugins}  - id: stamp\n    source: path:stamp\nreports:\n  formats: [ghost]\n");
    let found = diagnostics(&unknown, APIS, &test);
    let help: Vec<&str> = found.iter().flat_map(|found| found.help.iter().map(String::as_str)).collect();
    assert_eq!(help, ["expected one of `ctrf`, `junit`, `html`"], "never a plugin, which may be no reporter");
    let without = format!("{CONFIG}reports:\n  formats: [acmeReport]\n");
    assert_eq!(diagnostics(&without, APIS, &test).iter().map(|found| found.code).collect::<Vec<_>>(), [Code::V2302]);
}

fn project_codes(files: Vec<SourceFile>) -> Vec<Code> {
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().map(|found| found.code).collect()
}

const JSON_TESTS: &str = r#"{"tests": [{"id": "getsUser", "call": "users#get"}]}"#;
const JSON_CONFIG: &str = r#"{"syntaxVersion": 2, "project": "shop", "vars": {"baseUrl": "http://x"}, "profiles": [{"id": "dev", "default": true}]}"#;

#[test]
fn a_json_file_and_a_yaml_file_with_one_file_id_are_a_duplicate() {
    let yaml = tests("  - id: getsUser\n    call: users#get\n");
    let files = |second: &str| {
        vec![
            file("vibranium.config.yaml", CONFIG),
            file("services/users/users.api.yaml", APIS),
            file("services/users/crud.test.yaml", &yaml),
            file(second, JSON_TESTS),
        ]
    };
    assert_eq!(project_codes(files("services/users/crud.test.json")), [Code::V2001]);
    assert_eq!(project_codes(files("services/users/other.test.json")), []);
}

#[test]
fn json_files_compile_like_yaml_ones() {
    let api = r#"{"baseUrl": "${var.baseUrl}", "apis": [{"id": "get", "path": "/users/1"}]}"#;
    let files = vec![
        file("vibranium.config.json", JSON_CONFIG),
        file("services/users/users.api.json", api),
        file("services/users/crud.test.json", JSON_TESTS),
    ];
    assert_eq!(project_codes(files), []);
}

#[test]
fn two_config_files_are_a_duplicate() {
    let files = vec![file("vibranium.config.yaml", CONFIG), file("vibranium.config.json", JSON_CONFIG)];
    assert_eq!(project_codes(files), [Code::V2001]);
}

#[test]
fn a_step_root_v1019_shows_with_a_key_v1019_in_one_pass() {
    let text = tests(concat!(
        "  - id: putsFetched\n    steps:\n      - id: fetch\n        call: users#get\n",
        "      - call: users#put\n        vars: {id: '${fetch.body.id}'}\n",
        "  - id: getsOld\n    headers: {x-a: '1'}\n    steps:\n      - call: users#get\n",
    ));
    let compiled = diagnostics(CONFIG, APIS, &text);
    let old = compiled.iter().filter(|found| found.code == Code::V1019).count();
    assert!(old >= 2, "key and step root together: {compiled:?}");
    assert!(compiled.iter().all(|found| found.code == Code::V1019), "only the old spellings: {compiled:?}");
}

fn stages_of(config: &str, tests: &str) -> Vec<Stage> {
    let files = vec![
        file("vibranium.config.yaml", config),
        file("services/users/users.api.yaml", APIS),
        file("services/users/crud.test.yaml", tests),
    ];
    crate::compile(CompileInput { files, ..CompileInput::default() }).stages.into_iter().collect()
}

#[test]
fn link_records_the_stages_it_ran() {
    let clean = tests("  - id: getsUser\n    call: users#get\n");
    assert_eq!(stages_of(CONFIG, &clean), [Stage::Unit, Stage::Link, Stage::Follow, Stage::Lint]);
    let old = tests("  - id: getsUser\n    call: users#get\n    expect: {status: 2XX}\n");
    assert_eq!(stages_of(CONFIG, &old), [Stage::Unit, Stage::Link], "a file error keeps the follow-up checks out");
    let skipped = tests(
        "  - id: getsUser\n    skip: true\n    call: users#get\n    expect: {body: {match: {id: {type: string}}}}\n",
    );
    assert_eq!(
        stages_of(CONFIG, &skipped),
        [Stage::Unit, Stage::Link, Stage::Follow],
        "an old spelling builds no program"
    );
    let found = diagnostics(CONFIG, APIS, &skipped);
    assert!(
        found.iter().all(|found| found.stage == Some(Stage::Unit)
            || found.stage == Some(Stage::Link)
            || found.stage == Some(Stage::Follow)),
        "{found:?}"
    );
}
