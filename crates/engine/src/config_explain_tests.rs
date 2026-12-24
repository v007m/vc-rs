use std::sync::Arc;

use vc_testkit::{FakeVcs, MemoryEnvironment, MemorySources};

use super::{SETTINGS, duration};
use crate::reporting::{FILES, REPORTS_DIR};
use crate::run::{CONCURRENCY, PER_HOST};
use crate::sample::{builder, engine};
use crate::{Engine, EngineError, ExplainRequest};

const CONFIG: (&str, &[u8]) = (
    "vibranium.config.yaml",
    b"syntaxVersion: 2\ndefaults: {timeout: 20s}\nlimits: {concurrency: 4}\nreports: {dir: out, formats: [ctrf, html], html: {layout: single}}\nprofiles:\n  - id: dev\n    default: true\n    vars: {baseUrl: 'http://dev'}\n  - id: qa\nvars:\n  baseUrl: http://x\n",
);

fn project(environment: &[(&str, &str)]) -> Engine {
    builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[CONFIG])))
        .environment(Arc::new(MemoryEnvironment::new(environment)))
        .build()
        .unwrap()
}

async fn explained(engine: &Engine, key: &str, request: &ExplainRequest) -> String {
    engine.config_explain(key, request).await.unwrap().text
}

#[tokio::test]
async fn a_setting_shows_its_value_over_the_ones_it_replaced() {
    let layered = project(&[("VIB_DEFAULTS_TIMEOUT", "45s")]);
    let request = ExplainRequest { sets: vec!["defaults.timeout=1m".into()], ..ExplainRequest::default() };
    let expected = "defaults.timeout = 1m  (--set)\n  over 45s  (VIB_DEFAULTS_TIMEOUT)\n  over 20s  (vibranium.config.yaml)\n  over 30s  (built-in)\n";
    assert_eq!(explained(&layered, "defaults.timeout", &request).await, expected);
    let plain = explained(&engine(FakeVcs::default()), "defaults.timeout", &ExplainRequest::default()).await;
    assert_eq!(plain, "defaults.timeout = 30s  (built-in)\n");
}

#[tokio::test]
async fn the_judge_budget_shows_the_configs_value_under_the_layers() {
    let config: (&str, &[u8]) = (
        "vibranium.config.yaml",
        b"syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nai: {budget: {calls: 50, cost: 2.5}}\n",
    );
    let budgeted = builder(FakeVcs::default())
        .sources(Arc::new(MemorySources::new(&[config])))
        .environment(Arc::new(MemoryEnvironment::new(&[("VC_AI_BUDGET_CALLS", "20")])))
        .build()
        .unwrap();
    let calls = explained(&budgeted, "ai.budget.calls", &ExplainRequest::default()).await;
    assert_eq!(
        calls,
        "ai.budget.calls = 20  (VC_AI_BUDGET_CALLS)\n  over 50  (vibranium.config.yaml)\n  over 1000  (built-in)\n"
    );
    let cost = explained(&budgeted, "ai.budget.cost", &ExplainRequest::default()).await;
    assert_eq!(cost, "ai.budget.cost = 2.5  (vibranium.config.yaml)\n");
    let plain = explained(&engine(FakeVcs::default()), "ai.budget.calls", &ExplainRequest::default()).await;
    assert_eq!(plain, "ai.budget.calls = 1000  (built-in)\n");
    let users = explained(&engine(FakeVcs::default()), "ai.budget.users.calls", &ExplainRequest::default()).await;
    assert_eq!(users, "ai.budget.users.calls = 2000  (built-in)\n");
}

#[tokio::test]
async fn each_setting_reads_the_config() {
    let engine = project(&[]);
    let expected = [
        ("profiles", "profiles = dev  (vibranium.config.yaml)"),
        ("limits.concurrency", "limits.concurrency = 4  (vibranium.config.yaml)"),
        ("limits.connectionsPerHost", "limits.connectionsPerHost = 8  (built-in)"),
        ("reports.dir", "reports.dir = out  (vibranium.config.yaml)"),
        ("reports.formats", "reports.formats = ctrf,html  (vibranium.config.yaml)"),
        ("reports.html.layout", "reports.html.layout = single  (vibranium.config.yaml)"),
    ];
    for (key, line) in expected {
        let text = explained(&engine, key, &ExplainRequest::default()).await;
        assert_eq!(text.lines().next(), Some(line));
    }
    let named = ExplainRequest { profiles: vec!["qa".into()], ..ExplainRequest::default() };
    assert_eq!(
        explained(&engine, "profiles", &named).await,
        "profiles = qa  (--profile)\n  over dev  (vibranium.config.yaml)\n"
    );
}

#[tokio::test]
async fn the_retry_group_explains_each_of_its_settings() {
    let config: (&str, &[u8]) = (
        "vibranium.config.yaml",
        b"syntaxVersion: 2\ndefaults: {retry: {max: 1}}\nprofiles:\n  - id: dev\n    default: true\n",
    );
    let retrying = builder(FakeVcs::default()).sources(Arc::new(MemorySources::new(&[config]))).build().unwrap();
    let request = ExplainRequest { sets: vec!["defaults.retry.delay=50ms".into()], ..ExplainRequest::default() };
    let expected = "defaults.retry.max = 1  (vibranium.config.yaml)\n  over 0  (built-in)\n\
                    defaults.retry.delay = 50ms  (--set)\n  over 0s  (vibranium.config.yaml)\n  over 0s  (built-in)\n";
    assert_eq!(explained(&retrying, "defaults.retry", &request).await, expected);
    let bare = explained(&engine(FakeVcs::default()), "defaults.retry.max", &ExplainRequest::default()).await;
    assert_eq!(bare, "defaults.retry.max = 0  (built-in)\n");
}

#[tokio::test]
async fn a_var_shows_the_level_of_each_value() {
    let engine = project(&[("VIB_VAR_baseUrl", "http://env")]);
    let expected = "vars.baseUrl = http://env  (VIB_VAR_baseUrl)\n  over http://dev  (profile dev)\n  over http://x  (vibranium.config.yaml)\n";
    assert_eq!(explained(&engine, "vars.baseUrl", &ExplainRequest::default()).await, expected);
}

#[tokio::test]
async fn an_unknown_key_is_refused_with_the_closest_ones() {
    let engine = project(&[]);
    let error = engine.config_explain("defaults.timout", &ExplainRequest::default()).await.unwrap_err();
    let help = Some("did you mean `defaults.timeout`?".to_owned());
    assert_eq!(error, EngineError::Selection { reason: "unknown setting `defaults.timout`".into(), help });
    let error = engine.config_explain("vars.baseUlr", &ExplainRequest::default()).await.unwrap_err();
    assert_eq!(error.help().as_deref(), Some("did you mean `vars.baseUrl`?"));
    let error = engine.config_explain("zzz", &ExplainRequest::default()).await.unwrap_err();
    assert!(error.help().is_some_and(|help| help.starts_with("the settings are profiles, limits.concurrency")));
}

#[test]
fn the_built_in_values_are_the_engines() {
    let built_in = |key: &str| SETTINGS.iter().find(|(name, _, _)| *name == key).and_then(|(_, value, _)| *value);
    assert_eq!(built_in("limits.concurrency"), Some(CONCURRENCY.to_string().as_str()));
    assert_eq!(built_in("limits.connectionsPerHost"), Some(PER_HOST.to_string().as_str()));
    assert_eq!(built_in("reports.dir"), Some(REPORTS_DIR));
    assert_eq!(built_in("reports.formats"), Some(FILES.join(",").as_str()));
    assert_eq!(
        (duration(std::time::Duration::from_millis(250)), duration(std::time::Duration::from_secs(20))),
        ("250ms".to_owned(), "20s".to_owned())
    );
}
