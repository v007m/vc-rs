//! `vc check --fix` on files written in the old spellings of D851, D854 and D877: the certain
//! fixes give files that check clean, also when several old keys write the same new one.

use std::path::PathBuf;
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_engine::{CheckRequest, Engine, EngineBuilder};
use vc_model::Date;
use vc_testkit::{FixedClock, MemoryCompileCache, MemorySources};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// The files a fix changes, as path and text after.
type Changed = Vec<(String, String)>;

const CONFIG: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";
const API: &str = "apis:\n  - id: get\n    path: /users/1\n";
const API_PATH: &str = "services/users/users.api.yaml";
const TESTS_PATH: &str = "services/users/crud.test.yaml";
const CONFIG_PATH: &str = "vibranium.config.yaml";

fn engine(files: &[(&str, &str)]) -> Outcome<Engine> {
    let owned: Vec<(&str, &[u8])> = files.iter().map(|(path, text)| (*path, text.as_bytes())).collect();
    let today = Date::parse("2026-12-03").ok_or("not a date")?;
    Ok(EngineBuilder::new(PathBuf::from("/project"))
        .sources(Arc::new(MemorySources::new(&owned)))
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .clock(Arc::new(FixedClock(today)))
        .build()?)
}

/// The files after one `--fix`, and the codes that a check of them still reports.
fn fixed(config: &str, tests: &str) -> Outcome<(Changed, Vec<Code>)> {
    let engine = engine(&[(CONFIG_PATH, config), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    let after: Changed = report.changes.files.iter().map(|f| (f.path.clone(), f.after.clone())).collect();
    let pick = |path: &str, before: &str| {
        after.iter().find(|(changed, _)| changed == path).map_or_else(|| before.to_owned(), |(_, text)| text.clone())
    };
    let (config, tests) = (pick(CONFIG_PATH, config), pick(TESTS_PATH, tests));
    let again = engine_codes(&config, &tests)?;
    Ok((after, again))
}

fn engine_codes(config: &str, tests: &str) -> Outcome<Vec<Code>> {
    let engine = engine(&[(CONFIG_PATH, config), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.check(&CheckRequest::default())?;
    Ok(report.diagnostics.iter().map(|found| found.code).collect())
}

fn text_of<'a>(after: &'a [(String, String)], path: &str) -> &'a str {
    after.iter().find(|(changed, _)| changed == path).map_or("", |(_, text)| text.as_str())
}

const CALL: &str = "tests:\n  - id: getsUser\n    call: users#get\n";

#[test]
fn a_config_with_both_old_limit_spellings_is_fixed_into_one_limits() -> Outcome<()> {
    let old = format!("{CONFIG}defaults:\n  timeout: 5s\n  concurrency: 4\n  perHost: 2\nhooks:\n  threads: 3\n");
    let (after, left) = fixed(&old, CALL)?;
    let config = text_of(&after, CONFIG_PATH);
    assert_eq!(config.matches("limits").count(), 1, "{config}");
    for part in ["concurrency: 4", "connectionsPerHost: 2", "hookThreads: 3", "defaults:\n  timeout: 5s"] {
        assert!(config.contains(part), "{part}\n{config}");
    }
    assert!(!config.contains("hooks") && !config.contains("perHost"), "{config}");
    assert_eq!(left, [], "{config}");
    Ok(())
}

#[test]
fn the_defaults_move_keeps_comments() -> Outcome<()> {
    let old = format!("{CONFIG}defaults:\n  timeout: 30s   # per request\n  concurrency: 4\n  perHost: 2\n");
    let (after, left) = fixed(&old, CALL)?;
    let config = text_of(&after, CONFIG_PATH);
    assert!(config.contains("defaults:\n  timeout: 30s   # per request\n"), "{config}");
    assert!(config.contains("limits:\n  concurrency: 4\n  connectionsPerHost: 2\n"), "{config}");
    assert!(
        !config.contains("perHost: 2\n  perHost")
            && !config.contains("defaults:\n  timeout: 30s   # per request\n  concurrency"),
        "{config}"
    );
    assert_eq!(left, [], "{config}");
    Ok(())
}

#[test]
fn defaults_keys_with_limits_present_say_move_by_hand() -> Outcome<()> {
    let old = format!("{CONFIG}defaults:\n  timeout: 30s\n  concurrency: 4\n  perHost: 2\nlimits:\n  concurrency: 2\n");
    let engine = engine(&[(CONFIG_PATH, &old), (API_PATH, API), (TESTS_PATH, CALL)])?;
    let report = engine.check(&CheckRequest::default())?;
    let moved: Vec<_> = report.diagnostics.iter().filter(|d| d.code == Code::V1019).collect();
    assert_eq!(moved.len(), 2, "{:?}", report.diagnostics);
    assert_eq!(moved[0].message, "`concurrency` is now `limits.concurrency`");
    assert_eq!(moved[0].help, ["move it by hand: `limits` already exists"]);
    assert_eq!(moved[1].message, "`perHost` is now `limits.connectionsPerHost`");
    assert!(moved.iter().all(|d| d.fixes.is_empty()), "{moved:?}");
    assert!(report.diagnostics.iter().all(|d| d.code != Code::V1004), "{:?}", report.diagnostics);
    Ok(())
}

#[test]
fn test_keys_beside_steps_are_fixed_into_defaults() -> Outcome<()> {
    let tests = "tests:\n  - id: getsUser\n    headers: {x-a: '1'}\n    expect:\n      status: 200\n    steps:\n      - call: users#get\n";
    let (after, left) = fixed(CONFIG, tests)?;
    let file = text_of(&after, TESTS_PATH);
    assert_eq!(file.matches("defaults:").count(), 1, "{file}");
    assert!(file.contains("headers:") && file.contains("expect:") && file.contains("steps:"), "{file}");
    assert_eq!(left, [], "{file}");
    Ok(())
}

#[test]
fn old_generator_kinds_and_their_fake_reads_are_fixed_together() -> Outcome<()> {
    let config = format!(
        "{CONFIG}generators:\n  - id: teamName\n    fromRegExp: \"[A-Z]{{3}}\"\n  - id: tier\n    oneOf: [gold, silver]\n  - id: quantity\n    int: {{min: 1, max: 5}}\n  - id: bio\n    lorem: {{words: 4}}\n"
    );
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n    vars:\n      team: ${fake.teamName}\n      tier: ${fake.tier}\n";
    let (after, left) = fixed(&config, tests)?;
    let (config, tests) = (text_of(&after, CONFIG_PATH), text_of(&after, TESTS_PATH));
    assert!(config.contains("fake: string.fromRegExp('[A-Z]{3}')") && config.contains("number.int(1, 5)"), "{config}");
    assert!(config.contains("helpers.arrayElement('gold', 'silver')") && config.contains("lorem.words(4)"), "{config}");
    assert!(tests.contains("${generator.teamName}") && tests.contains("${generator.tier}"), "{tests}");
    assert_eq!(left, [], "{config}\n{tests}");
    Ok(())
}

#[test]
fn a_rename_into_an_existing_key_is_not_certain() -> Outcome<()> {
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n    vars:\n      a: 1\n    vars2:\n      b: 2\n";
    let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.check(&CheckRequest::default())?;
    let unknown: Vec<_> = report.diagnostics.iter().filter(|d| d.code == Code::V1004).collect();
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert!(unknown[0].fixes.iter().all(|fix| !fix.certain), "{:?}", unknown[0].fixes);
    Ok(())
}

#[test]
fn a_fix_that_duplicates_a_key_is_skipped_not_fatal() -> Outcome<()> {
    let tests = "tests:\n  - id: getsUser\n    call: users#get\n    vars:\n      a: 1\n    vars2:\n      b: 2\n    repeat: '3'\n";
    let (after, _) = fixed(CONFIG, tests)?;
    let file = text_of(&after, TESTS_PATH);
    assert!(file.contains("repeat: 3") && file.contains("vars2:"), "the other fix applies:\n{file}");
    Ok(())
}

#[test]
fn one_fix_clears_a_project_with_every_kind_of_old_spelling() -> Outcome<()> {
    let config = format!("{CONFIG}defaults:\n  timeout: 5s\n  concurrency: 4\n");
    let tests = concat!(
        "tests:\n  - id: getsUser\n    headers: {x-a: '1'}\n    steps:\n",
        "      - id: fetch\n        call: users#get\n        expect:\n          status: {gt: 199}\n",
        "      - call: users#get\n        vars: {a: '${fetch.status | base64}'}\n",
    );
    let (after, left) = fixed(&config, tests)?;
    let (config, tests) = (text_of(&after, CONFIG_PATH), text_of(&after, TESTS_PATH));
    assert!(config.contains("limits") && tests.contains("defaults:"), "{config}\n{tests}");
    assert!(tests.contains("$gt") && tests.contains("${step.fetch.status | toBase64}"), "{tests}");
    assert_eq!(left, [], "one run must clear every old spelling:\n{config}\n{tests}");
    Ok(())
}

/// Applies `--fix` pass after pass, as the CLI does, and returns the files then and the codes a
/// check still reports.
fn fixed_in_passes(tests: &str) -> Outcome<(String, Vec<Code>)> {
    let mut tests = tests.to_owned();
    for _ in 0..8 {
        let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, API), (TESTS_PATH, &tests)])?;
        let report = engine.fix(&CheckRequest::default())?;
        let Some(change) = report.changes.files.iter().find(|file| file.path == TESTS_PATH) else { break };
        tests.clone_from(&change.after);
    }
    let left = engine_codes(CONFIG, &tests)?;
    Ok((tests, left))
}

#[test]
fn allow_failure_true_beside_a_certain_fix_applies_and_leaves_v3105() -> Outcome<()> {
    let tests = "tests:\n  - id: getsUser\n    allowFailure: true\n    call: users#get\n    expect: {body: {match: {id: {type: string}}}}\n";
    let (after, left) = fixed(CONFIG, tests)?;
    let file = text_of(&after, TESTS_PATH);
    assert!(file.contains("$type") && file.contains("allowFailure"), "{file}");
    assert_eq!(left, [Code::V3105], "{file}");
    Ok(())
}

#[test]
fn skip_true_beside_a_certain_fix_applies_and_leaves_v3103() -> Outcome<()> {
    let tests = "tests:\n  - id: getsUser\n    skip: true\n    call: users#get\n    expect: {body: {match: {id: {type: string}}}}\n";
    let (after, left) = fixed(CONFIG, tests)?;
    let file = text_of(&after, TESTS_PATH);
    assert!(file.contains("$type"), "{file}");
    assert_eq!(left, [Code::V3103], "{file}");
    Ok(())
}

#[test]
fn a_step_root_beside_a_2xx_status_clears_in_repeated_passes() -> Outcome<()> {
    let tests = concat!(
        "tests:\n  - id: createsUser\n    steps:\n      - id: make\n        call: users#get\n",
        "        expect: {status: 2XX}\n      - call: users#get\n        vars: {a: '${make.status}'}\n",
    );
    let (file, left) = fixed_in_passes(tests)?;
    assert!(file.contains("${step.make.status}") && !file.contains("2XX"), "{file}");
    assert_eq!(left, [], "{file}");
    Ok(())
}

#[test]
fn a_fix_that_adds_an_error_a_ran_check_reports_is_dropped_with_its_reason() -> Outcome<()> {
    let api = "apis:\n  - id: put\n    method: PUT\n    path: /users/${var.userId}\n  - id: get\n    path: /users/1\n";
    let tests = "tests:\n  - id: putsUser\n    call: users#Put\n  - id: getsUser\n    call: users#Get\n";
    let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, api), (TESTS_PATH, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    assert_eq!(report.changes.titles, ["Write `users#get`"], "the other fix still applies");
    let left = report.not_applied.first().ok_or("the fix should be listed")?;
    assert!(left.reason.contains("V2101"), "{left:?}");
    Ok(())
}

#[test]
fn several_slips_in_one_test_apply_every_certain_fix() -> Outcome<()> {
    let tests = concat!(
        "tests:\n  - id: getsUser\n    call: users#get\n    tag: smoke\n",
        "    expects: {status: 200}\n    var: {id: 1}\n",
    );
    let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    let after = report.changes.files.iter().find(|file| file.path == TESTS_PATH).map(|file| file.after.as_str());
    let after = after.ok_or("the test file should be fixed")?;
    assert!(after.contains("tags: [smoke]") && after.contains("expect:") && after.contains("vars:"), "{after}");
    assert!(report.not_applied.is_empty(), "{:?}", report.not_applied);
    Ok(())
}

#[test]
fn fix_leaves_a_near_matcher_name_alone() -> Outcome<()> {
    let tests = concat!(
        "tests:\n  - id: getsUser\n    call: users#get\n    expect:\n      body:\n        match:\n",
        "          name: {$notEmpty: true}\n          when: {$type: Integer}\n",
    );
    let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    let after = report.changes.files.iter().find(|file| file.path == TESTS_PATH).map(|file| file.after.as_str());
    let after = after.ok_or("the case-only `Integer` should be fixed")?;
    assert!(after.contains("$notEmpty: true") && after.contains("$type: integer"), "{after}");
    let left = engine.check(&CheckRequest::default())?;
    let still: Vec<_> = left.diagnostics.iter().filter(|found| found.code == Code::V1004).collect();
    assert!(still.iter().all(|found| found.fixes.iter().all(|fix| !fix.certain)) && !still.is_empty(), "{still:?}");
    Ok(())
}

#[test]
fn fix_leaves_a_name_derived_id_alone() -> Outcome<()> {
    let tests = "tests:\n  - id: getUser\n    name: Reads one user\n    call: users#get\n";
    let engine = engine(&[(CONFIG_PATH, CONFIG), (API_PATH, API), (TESTS_PATH, tests)])?;
    let report = engine.fix(&CheckRequest::default())?;
    assert!(report.changes.files.is_empty(), "{:?}", report.changes.files);
    let left = engine.check(&CheckRequest::default())?;
    let found: Vec<_> = left.diagnostics.iter().filter(|found| found.code == Code::V4001).collect();
    assert!(found.iter().all(|found| found.fixes.iter().all(|fix| !fix.certain)) && !found.is_empty(), "{found:?}");
    Ok(())
}

#[test]
fn a_case_only_tag_fix_also_edits_the_alert_and_the_schedule() -> Outcome<()> {
    let config = format!(
        "{CONFIG}alerts:\n  - on: failed\n    tags: [Smoke]\n    notify:\n      - webhook: {{url: \"https://example.invalid/hook\"}}\n\
         schedules:\n  - id: nightly\n    cron: \"0 2 * * *\"\n    selectors: [\"-t Smoke\", \"users.crud#getsUser\"]\n"
    );
    let tests = "tests:\n  - id: getsUser\n    tags: [Smoke]\n    call: users#get\n";
    let (after, _) = fixed(&config, tests)?;
    let config = text_of(&after, CONFIG_PATH);
    assert!(config.contains("tags: [smoke]") && config.contains("\"-t smoke\""), "{config}");
    assert!(text_of(&after, TESTS_PATH).contains("tags: [smoke]"));
    Ok(())
}
