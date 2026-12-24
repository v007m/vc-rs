use std::sync::Arc;
use std::time::Duration;

use vc_interfaces::{ConfigEntry, ConfigSource, ConfigSourceError};
use vc_model::{AiBudget, Program, Retry};

use super::{Named, Settings};
use crate::EngineError;

struct Layer(Vec<ConfigEntry>);

impl ConfigSource for Layer {
    fn entries(&self) -> Result<Vec<ConfigEntry>, ConfigSourceError> {
        Ok(self.0.clone())
    }
}

struct Broken;

impl ConfigSource for Broken {
    fn entries(&self) -> Result<Vec<ConfigEntry>, ConfigSourceError> {
        Err(ConfigSourceError::Malformed { origin: ".env".into(), entry: "oops".into() })
    }
}

fn layer(origin: &str, pairs: &[(&str, &str)]) -> Layer {
    Layer(pairs.iter().map(|(key, value)| ConfigEntry::new(*key, *value, origin)).collect())
}

#[test]
fn later_layers_win_and_the_flags_sit_below_set() {
    let env = layer(".env", &[("profiles", "dev"), ("limits.concurrency", "2")]);
    let set = layer("--set", &[("limits.concurrency", "8"), ("vars.userId", "7")]);
    let flags = [
        ConfigEntry::new("profiles", "staging, eu", "--profile"),
        ConfigEntry::new("limits.concurrency", "4", "--concurrency"),
    ];
    let settings = Settings::resolve(&[&env, &set], &flags).unwrap();
    let profiles = Named { names: vec!["staging".into(), "eu".into()], origin: "--profile".into() };
    assert_eq!(settings.profiles, Some(profiles));
    assert_eq!(settings.concurrency, Some(8));
    assert_eq!(settings.vars, [("userId".to_owned(), "7".to_owned())]);
}

#[test]
fn every_key_reads_its_value() {
    let pairs = [
        ("limits.connectionsPerHost", "3"),
        ("defaults.timeout", "2s"),
        ("defaults.retry.max", "0"),
        ("defaults.retry.delay", "250ms"),
        ("reports.dir", "out"),
        ("reports.formats", "ctrf,junit"),
        ("reports.html.layout", "single"),
    ];
    let settings = Settings::resolve(&[&layer("--set", &pairs)], &[]).unwrap();
    assert_eq!(settings.per_host, Some(3));
    assert_eq!(settings.timeout.map(vc_model::Duration::get), Some(Duration::from_secs(2)));
    assert_eq!(settings.retry_max, Some(0));
    assert_eq!(settings.retry_delay.map(vc_model::Duration::get), Some(Duration::from_millis(250)));
    assert_eq!(settings.reports_folder(), Some("out"));
    assert!(!settings.project_reports_dir(), "`--set` is the user's");
    assert_eq!(settings.formats.map(|formats| formats.names), Some(vec!["ctrf".into(), "junit".into()]));
    assert_eq!(settings.html_single_file, Some(true));
    assert_eq!(Settings::resolve(&[], &[]).unwrap(), Settings::default());
}

#[test]
fn the_report_folder_keeps_the_layer_that_set_it_last() {
    let env = layer(".env", &[("reports.dir", "../out")]);
    let settings = Settings::resolve(&[&env], &[]).unwrap();
    assert!(settings.project_reports_dir(), "the project's `.env` is the project's (D327)");
    let process = layer("VIB_REPORTS_DIR", &[("reports.dir", "../out")]);
    let settings = Settings::resolve(&[&env, &process], &[]).unwrap();
    assert_eq!(settings.reports_folder(), Some("../out"));
    assert!(!settings.project_reports_dir(), "the same value from the process environment is the user's");
    assert!(Settings::default().project_reports_dir(), "no layer set it, so the config's folder holds");
}

#[test]
fn an_unknown_key_or_a_bad_value_names_its_layer() {
    let error = Settings::resolve(&[&layer("--set", &[("colour", "red")])], &[]).unwrap_err();
    assert_eq!(error.to_string(), "--set: `colour`: not a setting");
    assert!(error.help().is_some_and(|help| help.contains("vars.<name>")), "{error:?}");
    for (key, value) in [
        ("limits.concurrency", "0"),
        ("limits.connectionsPerHost", "x"),
        ("defaults.timeout", "soon"),
        ("defaults.retry.max", "-1"),
        ("defaults.retry.delay", "soon"),
        ("reports.dir", " "),
        ("reports.html.layout", "x"),
    ] {
        let error = Settings::resolve(&[&layer("VIB_PROFILE", &[(key, value)])], &[]).unwrap_err();
        assert!(matches!(&error, EngineError::Setting { origin, .. } if origin == "VIB_PROFILE"), "{error:?}");
    }
}

#[test]
fn applied_settings_replace_the_configs_defaults_field_by_field() {
    let written = Retry { attempts: 2, delay: vc_model::Duration::new(Duration::from_secs(1)) };
    let mut program = Program::default();
    program.config.defaults.retry = Some(written);
    let mut program = Arc::new(program);
    let attempts = Settings { retry_max: Some(5), ..Settings::default() };
    attempts.apply(&mut program);
    assert_eq!(program.config.defaults.retry, Some(Retry { attempts: 5, ..written }));
    let mut bare = Arc::new(Program::default());
    let delay = Settings { retry_delay: Some(written.delay), timeout: Some(written.delay), ..Settings::default() };
    delay.apply(&mut bare);
    assert_eq!(bare.config.defaults.retry, Some(Retry { attempts: 0, delay: written.delay }));
    assert_eq!(bare.config.defaults.timeout, Some(written.delay));
    let mut untouched = Arc::new(Program::default());
    Settings::default().apply(&mut untouched);
    assert_eq!((untouched.config.defaults.retry, untouched.config.defaults.timeout), (None, None));
}

#[test]
fn set_ai_budget_calls_and_cost_replace_the_configs_budget() {
    let set = layer("--set", &[("ai.budget.calls", "20"), ("ai.budget.cost", "0.5")]);
    let settings = Settings::resolve(&[&set], &[]).unwrap();
    assert_eq!((settings.budget_calls, settings.budget_cost), (Some(20), Some(500_000_000_000)));
    let mut program = Arc::new(Program::default());
    settings.apply(&mut program);
    assert_eq!(program.config.ai_budget, AiBudget { cost: Some(500_000_000_000), calls: 20, ..AiBudget::default() });
    let calls_only = Settings { budget_calls: Some(3), ..Settings::default() };
    let mut written = Program::default();
    written.config.ai_budget.cost = Some(7);
    let mut written = Arc::new(written);
    calls_only.apply(&mut written);
    assert_eq!(written.config.ai_budget, AiBudget { cost: Some(7), calls: 3, ..AiBudget::default() });
    for (key, value) in [
        ("ai.budget.calls", "-1"),
        ("ai.budget.cost", "lots"),
        ("ai.budget.users.calls", "x"),
        ("ai.budget.users.cost", "-"),
        ("ai.budget.paraphrase.calls", "1.5"),
        ("ai.budget.paraphrase.cost", "free"),
    ] {
        let error = Settings::resolve(&[&layer("--set", &[(key, value)])], &[]).unwrap_err();
        assert!(error.to_string().contains(key), "{error}");
    }
}

#[test]
fn a_layer_that_cannot_be_read_stops_the_run() {
    let error = Settings::resolve(&[&Broken, &layer("--set", &[])], &[]).unwrap_err();
    assert_eq!(error.to_string(), ".env: `oops` is not key=value");
}

#[test]
fn var_entries_are_overrides_apart_from_the_config_vars() {
    let set = layer("--set", &[("vars.region", "eu"), ("var.region", "ap"), ("var.page", "3")]);
    let settings = Settings::resolve(&[&set], &[]).unwrap();
    assert_eq!(settings.vars, [("region".to_owned(), "eu".to_owned())]);
    assert_eq!(settings.overrides, [("region".to_owned(), "ap".to_owned()), ("page".to_owned(), "3".to_owned())]);
    assert_eq!(settings.repeat, None);
}

#[test]
fn set_defaults_retry_is_retry_max() {
    let settings = Settings::resolve(&[&layer("--set", &[("defaults.retry", "2")])], &[]).unwrap();
    assert_eq!(settings.retry_max, Some(2));
}

#[test]
fn old_key_defaults_retry_attempts_is_read_with_notice() {
    let entries = [ConfigEntry::new("defaults.retry.attempts", "4", "--set")];
    assert_eq!(Settings::applied(&entries).unwrap().retry_max, Some(4));
    assert_eq!(super::renamed_key("defaults.retry.attempts"), "defaults.retry.max");
    assert_eq!(super::renamed_key("defaults.retry"), "defaults.retry", "a shorter spelling is no old key");
}

#[test]
fn set_ai_budget_paraphrase_replaces_the_rewriters_pool_only() {
    let set = layer("--set", &[("ai.budget.paraphrase.calls", "12"), ("ai.budget.paraphrase.cost", "0.25")]);
    let settings = Settings::resolve(&[&set], &[]).unwrap();
    let mut program = Arc::new(Program::default());
    settings.apply(&mut program);
    let budget = program.config.ai_budget;
    assert_eq!(budget.paraphrase, vc_model::PoolBudget { cost: Some(250_000_000_000), calls: 12 });
    assert_eq!((budget.users.calls, budget.calls), (2000, 1000), "the other pools are apart");
    let env = layer("environment", &[("ai.budget.paraphrase.calls", "3")]);
    assert_eq!(Settings::resolve(&[&env], &[]).unwrap().paraphrase_calls, Some(3));
    assert_eq!(super::vc_spelling("ai.budget.paraphrase.calls"), "VC_AI_BUDGET_PARAPHRASE_CALLS");
}

#[test]
fn set_ai_budget_users_replaces_the_simulated_users_pool_only() {
    let set = layer("--set", &[("ai.budget.users.calls", "40"), ("ai.budget.users.cost", "1.5")]);
    let settings = Settings::resolve(&[&set], &[]).unwrap();
    let mut program = Arc::new(Program::default());
    settings.apply(&mut program);
    let budget = program.config.ai_budget;
    assert_eq!(budget.users, vc_model::PoolBudget { cost: Some(1_500_000_000_000), calls: 40 });
    assert_eq!((budget.calls, budget.cost), (1000, None), "the judges' pool is apart");
}

#[test]
fn the_tui_theme_is_dark_or_light() {
    let settings = Settings::resolve(&[&layer("the user config", &[("tui.theme", "light")])], &[]).unwrap();
    assert_eq!(settings.tui_theme.as_deref(), Some("light"));
    let error = Settings::resolve(&[&layer("--set", &[("tui.theme", "blue")])], &[]).unwrap_err();
    assert_eq!(error.to_string(), "--set: `tui.theme`: `blue` is not `dark` or `light`");
}
