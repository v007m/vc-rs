use std::path::PathBuf;
use std::sync::Arc;

use vc_diagnostics::Code;
use vc_interfaces::SourceProvider;
use vc_testkit::{MemoryCompileCache, MemorySources};

use crate::{CheckRequest, EngineBuilder};

const API: (&str, &str) = ("services/sample/sample.api.yaml", "apis:\n  - id: createUser\n    path: /users\n");
const TESTS: (&str, &str) = (
    "services/sample/nits.test.yaml",
    "tests:\n  - id: makesUser\n    tags: [smoke-test]\n    call: sample#createUser\n",
);

/// What a check of a project with `config`'s lines after the profile finds, as code, line and message.
fn found(config: &str) -> Vec<(Code, u32, String)> {
    let report = checked(config);
    report.diagnostics.iter().map(|d| (d.code, d.primary.span.start.line, d.message.clone())).collect()
}

/// The check of a project with `config`'s lines after the profile.
fn checked(config: &str) -> crate::CheckReport {
    checked_with(config, &[])
}

/// The check of a project with `config`'s lines after the profile and the files `extra`.
fn checked_with(config: &str, extra: &[(&str, &str)]) -> crate::CheckReport {
    let config = format!("syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n{config}");
    let mut files =
        vec![("vibranium.config.yaml", config.as_bytes()), (API.0, API.1.as_bytes()), (TESTS.0, TESTS.1.as_bytes())];
    files.extend(extra.iter().map(|(path, text)| (*path, text.as_bytes())));
    let sources: Arc<dyn SourceProvider> = Arc::new(MemorySources::new(&files));
    let engine = EngineBuilder::new(PathBuf::from("/project"))
        .sources(sources)
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .build()
        .unwrap();
    engine.check(&CheckRequest::default()).unwrap()
}

#[test]
fn a_schedule_selector_that_names_nothing_is_v2003_and_one_that_selects_nothing_v4021() {
    let config = concat!(
        "schedules:\n  - id: nightly\n    cron: \"0 2 * * *\"\n",
        "    selectors: [sample.nits#makesUser, nope.nope, \"-t smoke\", \"--grep zzz\", \"-t smoke-test\", \"sample.*\", \"nope.*\"]\n",
    );
    let shown = found(config);
    let codes: Vec<(Code, u32)> = shown.iter().map(|(code, line, _)| (*code, *line)).collect();
    assert_eq!(codes, [(Code::V2003, 8), (Code::V4021, 8), (Code::V4021, 8), (Code::V4021, 8)], "{shown:?}");
    assert!(shown[0].2.contains("nope.nope"), "{shown:?}");
    assert!(shown[1].2.contains("smoke") && shown[2].2.contains("zzz") && shown[3].2.contains("nope.*"), "{shown:?}");
}

#[test]
fn an_alert_tag_no_test_has_is_v4021() {
    let config = "alerts:\n  - on: failed\n    tags: [Smoke_Test, smoke-test]\n    notify: [{webhook: {url: 'https://x.test/h'}}]\n";
    let shown = found(config);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!((shown[0].0, shown[0].1), (Code::V4021, 7), "{shown:?}");
    assert!(shown[0].2.contains("Smoke_Test"), "{shown:?}");
}

#[test]
fn a_literal_setting_is_checked_beside_a_templated_one() {
    let config = "alerts:\n  - on: failed\n    notify:\n      - pagerduty: {routingKey: '${secret.PD_KEY}', severity: fatal}\n      - pagerduty: {routingKey: '${secret.PD_KEY}'}\n";
    let shown = found(config);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!((shown[0].0, shown[0].1), (Code::V5117, 8), "{shown:?}");
    assert!(shown[0].2.contains("severity"), "{shown:?}");
}

/// An alert tag or a selector's tag close to a test's names it; the alert tag gets it as a fix,
/// certain only when the case alone differs.
#[test]
fn a_tag_close_to_a_test_tag_is_named_with_a_fix_on_an_alert() {
    let config = concat!(
        "alerts:\n  - on: failed\n    tags: [Smoke-Test, smoke-tst]\n    notify: [{webhook: {url: 'https://x.test/h'}}]\n",
        "schedules:\n  - id: nightly\n    cron: \"0 2 * * *\"\n    selectors: [\"-t Smoke-Test\"]\n",
    );
    let report = checked(config);
    let mut shown: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| (d.help.clone(), d.fixes.iter().map(|fix| (fix.title.clone(), fix.certain)).collect::<Vec<_>>()))
        .collect();
    shown.sort();
    let help = || vec!["did you mean the tag `smoke-test`?".to_owned()];
    let fix = |certain| vec![("Write `smoke-test`".to_owned(), certain)];
    assert_eq!(shown, [(help(), Vec::new()), (help(), fix(false)), (help(), fix(true))], "{shown:?}");
}

/// A tag a file has but no test runs under is not offered back as its own fix: no help naming
/// it and no fix writing `nightly` again, which `vc fix` would apply forever.
#[test]
fn a_tag_only_an_empty_file_has_gets_no_fix_that_writes_it_back() {
    let config = concat!(
        "alerts:\n  - on: failed\n    tags: [nightly]\n    notify: [{webhook: {url: 'https://x.test/h'}}]\n",
        "schedules:\n  - id: nightly\n    cron: \"0 2 * * *\"\n    selectors: [\"-t nightly\"]\n",
    );
    let report = checked_with(config, &[("services/sample/later.test.yaml", "tags: [nightly]\ntests: []\n")]);
    let shown: Vec<_> = report.diagnostics.iter().filter(|d| d.code == Code::V4021).collect();
    assert_eq!(shown.len(), 2, "{:?}", report.diagnostics);
    for found in shown {
        assert!(found.fixes.is_empty(), "{found:?}");
        assert!(found.help.iter().all(|help| !help.contains("did you mean")), "{found:?}");
    }
}
