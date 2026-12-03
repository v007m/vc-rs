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
