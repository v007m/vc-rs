use std::sync::Arc;

use vc_interfaces::{ConfigEntry, ConfigSource, ConfigSourceError};
use vc_testkit::{MemoryEnvironment, config_source_suite};

use super::{DotEnv, SetFlags, EnvVars};

fn pairs(vars: &[(String, String)]) -> Vec<(&str, &str)> {
    vars.iter().map(|(name, value)| (name.as_str(), value.as_str())).collect()
}

#[test]
fn a_dot_env_meets_the_config_source_contract() {
    config_source_suite(&DotEnv::parse("VIB_PROFILE=staging\nTOKEN=x\n").unwrap());
    config_source_suite(&DotEnv::default());
}

#[test]
fn a_dot_env_reads_names_values_comments_exports_and_quotes() {
    let text = "# a comment\n\nTOKEN=abc\nexport BASE_URL = http://x \nQUOTED=\"a b\"\nSINGLE='c'\nEMPTY=\n";
    let env = DotEnv::parse(text).unwrap();
    let expected = [("TOKEN", "abc"), ("BASE_URL", "http://x"), ("QUOTED", "a b"), ("SINGLE", "c"), ("EMPTY", "")];
    assert_eq!(pairs(env.vars()), expected);
}

#[test]
fn only_the_vc_and_old_vib_lines_of_a_dot_env_are_settings() {
    let env = DotEnv::parse("TOKEN=abc\nVIB_PROFILE=staging\nVC_PROFILES=ci\n").unwrap();
    let expected = [ConfigEntry::new("profiles", "staging", ".env"), ConfigEntry::new("profiles", "ci", ".env")];
    assert_eq!(env.entries().unwrap(), expected);
}

#[test]
fn a_dot_env_line_without_an_equals_sign_is_malformed() {
    let error = DotEnv::parse("TOKEN=abc\njust words\n").unwrap_err();
    assert_eq!(error, ConfigSourceError::Malformed { origin: ".env".into(), entry: "just words".into() });
    assert!(DotEnv::parse("=value").is_err(), "a name is required");
    assert!(DotEnv::parse("TWO WORDS=value").is_err(), "a name has no spaces");
}

#[test]
fn a_project_without_a_dot_env_has_an_empty_layer() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(DotEnv::read(dir.path()).unwrap(), DotEnv::default());
    std::fs::write(dir.path().join(".env"), "VIB_PROFILE=qa\n").unwrap();
    assert_eq!(DotEnv::read(dir.path()).unwrap().entries().unwrap(), [ConfigEntry::new("profiles", "qa", ".env")]);
}

#[cfg(unix)]
#[test]
fn a_dot_env_that_is_a_link_is_not_followed() {
    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secrets"), "TOKEN=x\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("secrets"), dir.path().join(".env")).unwrap();
    let error = DotEnv::read(dir.path()).unwrap_err();
    assert!(matches!(error, ConfigSourceError::Unreadable { .. }), "{error}");
}

#[test]
fn env_vars_meet_the_config_source_contract_and_read_vc_profiles() {
    let environment = Arc::new(MemoryEnvironment::new(&[("VC_PROFILES", "staging"), ("HOME", "/h")]));
    let vars = EnvVars::new(environment);
    config_source_suite(&vars);
    assert_eq!(vars.entries().unwrap(), [ConfigEntry::new("profiles", "staging", "VC_PROFILES")]);
    assert_eq!(EnvVars::new(Arc::new(MemoryEnvironment::new(&[]))).entries().unwrap(), []);
}

#[test]
fn set_flags_meet_the_config_source_contract_and_keep_their_order() {
    let flags = SetFlags::new(vec!["defaults.concurrency=4".into(), "vars.userId = 7".into()]);
    config_source_suite(&flags);
    let expected =
        [ConfigEntry::new("defaults.concurrency", "4", "--set"), ConfigEntry::new("vars.userId", "7", "--set")];
    assert_eq!(flags.entries().unwrap(), expected);
}

#[test]
fn a_set_flag_without_a_value_is_malformed() {
    let error = SetFlags::new(vec!["concurrency".into()]).entries().unwrap_err();
    assert_eq!(error.to_string(), "--set: `concurrency` is not key=value");
}

#[test]
fn every_setting_has_a_vc_name_and_vars_keep_their_case() {
    let environment = Arc::new(MemoryEnvironment::new(&[
        ("VC_LIMITS_CONCURRENCY", "4"),
        ("VC_LIMITS_CONNECTIONS_PER_HOST", "2"),
        ("VC_DEFAULTS_TIMEOUT", "3s"),
        ("VC_DEFAULTS_RETRY_MAX", "1"),
        ("VC_DEFAULTS_RETRY_DELAY", "50ms"),
        ("VC_REPORTS_DIR", "out"),
        ("VC_REPORTS_FORMATS", "ctrf,junit"),
        ("VC_VAR_userId", "7"),
        ("VC_VAR_", "nameless"),
        ("VC_UNKNOWN", "x"),
    ]));
    let expected = [
        ConfigEntry::new("limits.concurrency", "4", "VC_LIMITS_CONCURRENCY"),
        ConfigEntry::new("limits.connectionsPerHost", "2", "VC_LIMITS_CONNECTIONS_PER_HOST"),
        ConfigEntry::new("defaults.timeout", "3s", "VC_DEFAULTS_TIMEOUT"),
        ConfigEntry::new("defaults.retry.max", "1", "VC_DEFAULTS_RETRY_MAX"),
        ConfigEntry::new("defaults.retry.delay", "50ms", "VC_DEFAULTS_RETRY_DELAY"),
        ConfigEntry::new("reports.dir", "out", "VC_REPORTS_DIR"),
        ConfigEntry::new("reports.formats", "ctrf,junit", "VC_REPORTS_FORMATS"),
        ConfigEntry::new("vars.userId", "7", "VC_VAR_userId"),
    ];
    assert_eq!(EnvVars::new(environment).entries().unwrap(), expected);
}

#[test]
fn the_old_vib_names_are_still_read_below_the_vc_ones() {
    let environment = Arc::new(MemoryEnvironment::new(&[
        ("VC_PROFILES", "ci"),
        ("VIB_PROFILE", "old"),
        ("VIB_DEFAULTS_CONCURRENCY", "4"),
        ("VIB_DEFAULTS_PER_HOST", "2"),
        ("VIB_VAR_userId", "7"),
        ("VC_VAR_userId", "8"),
    ]));
    let entries = EnvVars::new(environment).entries().unwrap();
    let keys: Vec<(&str, &str)> = entries.iter().map(|entry| (entry.key.as_str(), entry.value.as_str())).collect();
    assert_eq!(
        keys,
        [
            ("profiles", "old"),
            ("limits.concurrency", "4"),
            ("limits.connectionsPerHost", "2"),
            ("profiles", "ci"),
            ("vars.userId", "7"),
            ("vars.userId", "8"),
        ]
    );
    assert_eq!(super::old_names(["VC_PROFILES", "VIB_PROFILE", "VIB_PROFILE", "HOME"]), ["VIB_PROFILE"]);
}

#[test]
fn a_dot_env_sets_vars_through_vc_and_old_vib_names() {
    let env = DotEnv::parse("VC_VAR_who=dotenv\nVIB_LIMITS=1\nVC_LIMITS_CONNECTIONS_PER_HOST=3\nVIB_DEFAULTS_PER_HOST=5\n").unwrap();
    let expected = [
        ConfigEntry::new("limits.connectionsPerHost", "5", ".env"),
        ConfigEntry::new("vars.who", "dotenv", ".env"),
        ConfigEntry::new("limits.connectionsPerHost", "3", ".env"),
    ];
    assert_eq!(env.entries().unwrap(), expected);
}

#[test]
fn every_vib_var_advises_a_vc_name_that_is_read() {
    for (old, key) in super::VIB_VARS {
        let new = super::successor(old).unwrap_or_else(|| panic!("`{old}` has no successor"));
        let environment = Arc::new(MemoryEnvironment::new(&[(new.as_str(), "1")]));
        let entries = EnvVars::new(environment).entries().unwrap();
        assert_eq!(entries, [ConfigEntry::new(*key, "1", new.clone())], "`{old}` advises `{new}`");
    }
    assert_eq!(super::successor("VIB_DEFAULTS_RETRY_ATTEMPTS").as_deref(), Some("VC_DEFAULTS_RETRY_MAX"));
    assert_eq!(super::successor("VIB_VAR_userId").as_deref(), Some("VC_VAR_userId"));
    assert_eq!(super::successor("VIB_CACHE_KEY").as_deref(), Some("VC_CACHE_KEY"));
    assert_eq!(super::successor("VIB_NOPE"), None);
}

#[test]
fn only_a_vc_name_vc_does_not_read_is_unread() {
    let names = ["VC_PROFILES", "VC_PROFILE", "VC_VAR_x", "VC_CACHE_KEY", "VC_TYPO", "VC_TYPO", "VIB_X", "HOME", "VC_VAR_"];
    assert_eq!(super::unread_vc_names(names), ["VC_PROFILE", "VC_TYPO", "VC_VAR_"]);
}
