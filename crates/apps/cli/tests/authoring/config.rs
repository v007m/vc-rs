//! `vc config explain <key>` shows a config value and the layer that set it (D129): built-in,
//! user config, project config, profile, `.env`, `VIB_*` or `--set`.

use crate::{CONFIG, Project, said};

/// What `vc config explain <key>` prints, with `env` set, asserting it succeeded.
fn explain(project: &Project, key: &str, env: Option<(&str, &str)>) -> String {
    let mut vc = project.vc(&["config", "explain", key]);
    if let Some((name, value)) = env {
        vc.env(name, value);
    }
    let output = vc.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_value_nobody_set_comes_from_the_built_in_defaults() {
    let project = Project::new(&[CONFIG]);
    let text = explain(&project, "defaults.timeout", None);
    assert!(text.contains("30s") && text.contains("built-in"), "{text}");
}

#[test]
fn a_value_the_project_sets_names_the_config_file() {
    let config = format!("{}defaults:\n  timeout: 20s\n", CONFIG.1);
    let project = Project::new(&[(CONFIG.0, &config)]);
    let text = explain(&project, "defaults.timeout", None);
    assert!(text.contains("20s") && text.contains("vibranium.config.yaml"), "{text}");
}

#[test]
fn an_environment_variable_wins_and_is_named() {
    let config = format!("{}defaults:\n  timeout: 20s\n", CONFIG.1);
    let project = Project::new(&[(CONFIG.0, &config)]);
    let text = explain(&project, "defaults.timeout", Some(("VIB_DEFAULTS_TIMEOUT", "45s")));
    assert!(text.contains("45s") && text.contains("VIB_DEFAULTS_TIMEOUT"), "{text}");
}

#[test]
fn vc_variables_are_read_and_the_old_vib_ones_still_work_with_a_v4018_warning() {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n  - id: ci\n";
    let project = Project::new(&[(CONFIG.0, config)]);
    let text = explain(&project, "profiles", Some(("VC_PROFILES", "ci")));
    assert!(text.starts_with("profiles = ci  (VC_PROFILES)"), "{text}");
    let output = project.vc(&["config", "explain", "profiles"]).env("VIB_PROFILE", "ci").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("profiles = ci  (VIB_PROFILE)"), "{stdout}");
    let shown = said(&output);
    assert!(shown.contains("V4018") && shown.contains("`VIB_PROFILE`") && shown.contains("VC_PROFILES"), "{shown}");
    assert!(!shown.contains("ci\n  over"), "the value is not echoed in the warning: {shown}");
}

#[test]
fn the_old_setting_names_are_read_as_the_new_ones_and_reported() {
    let project = Project::new(&[CONFIG]);
    let set = ["config", "explain", "limits.concurrency", "--set", "defaults.concurrency=3"];
    let output = project.vc(&set).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("limits.concurrency = 3  (--set)"), "{text}");
    let shown = said(&output);
    assert!(shown.contains("--set 'defaults.concurrency' is now 'limits.concurrency'; read as that"), "{shown}");
    assert!(!shown.contains("V1019"), "{shown}");
}

#[test]
fn a_profile_var_names_its_profile() {
    let config = "syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\nprofiles:\n  - id: dev\n    default: true\n    vars: {baseUrl: 'http://dev'}\n";
    let project = Project::new(&[(CONFIG.0, config)]);
    let text = explain(&project, "vars.baseUrl", None);
    assert!(text.contains("http://dev") && text.contains("dev"), "{text}");
    assert!(text.contains("http://x"), "the value it overrides is shown too:\n{text}");
}

/// `defaults.retry` names its two settings; `--set` overrides one and leaves the other.
#[test]
fn the_retry_group_shows_its_attempts_and_delay_and_set_overrides_one() {
    let config = format!("{}defaults:\n  retry: {{max: 1}}\n", CONFIG.1);
    let project = Project::new(&[(CONFIG.0, &config)]);
    let expected = "defaults.retry.max = 1  (vibranium.config.yaml)\n  over 0  (built-in)\n\
                    defaults.retry.delay = 0s  (vibranium.config.yaml)\n  over 0s  (built-in)\n";
    assert_eq!(explain(&project, "defaults.retry", None), expected);
    let set = ["config", "explain", "defaults.retry.max", "--set", "defaults.retry.max=3"];
    let output = project.vc(&set).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("defaults.retry.max = 3  (--set)\n  over 1  (vibranium.config.yaml)"), "{text}");
}

#[test]
fn an_unknown_key_is_refused_with_the_closest_one() {
    let project = Project::new(&[CONFIG]);
    let output = project.vc(&["config", "explain", "defaults.timout"]).output().unwrap();
    assert!(!output.status.success());
    assert!(said(&output).contains("defaults.timeout"), "{}", said(&output));
}

#[test]
fn vib_defaults_retry_attempts_advises_vc_defaults_retry_max() {
    let project = Project::new(&[CONFIG]);
    let output = project
        .vc(&["config", "explain", "defaults.retry.max"])
        .env("VIB_DEFAULTS_RETRY_ATTEMPTS", "3")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let shown = said(&output);
    assert!(shown.contains("V4018") && shown.contains("rename it `VC_DEFAULTS_RETRY_MAX`"), "{shown}");
    let renamed =
        project.vc(&["config", "explain", "defaults.retry.max"]).env("VC_DEFAULTS_RETRY_MAX", "3").output().unwrap();
    assert!(String::from_utf8_lossy(&renamed.stdout).starts_with("defaults.retry.max = 3  (VC_DEFAULTS_RETRY_MAX)"));
}

#[test]
fn vc_profile_gets_v4020_with_profiles_help() {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n  - id: staging\n";
    let project = Project::new(&[(CONFIG.0, config)]);
    let output = project.vc(&["config", "explain", "profiles"]).env("VC_PROFILE", "staging").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let shown = said(&output);
    assert!(shown.contains("V4020") && shown.contains("`VC_PROFILE`") && shown.contains("`VC_PROFILES`"), "{shown}");
    assert!(!shown.contains("staging"), "the value is not echoed: {shown}");
    let typo = project.vc(&["config", "explain", "profiles"]).env("VC_DEFAULTS_TIMOUT", "1s").output().unwrap();
    assert!(said(&typo).contains("did you mean `VC_DEFAULTS_TIMEOUT`?"), "{}", said(&typo));
}

#[test]
fn set_defaults_retry_is_retry_max() {
    let project = Project::new(&[CONFIG]);
    let set = ["config", "explain", "defaults.retry.max", "--set", "defaults.retry=2"];
    let output = project.vc(&set).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("defaults.retry.max = 2  (--set)"));
    assert!(!said(&output).contains("V1019"), "a shorter spelling is no old key: {}", said(&output));
}

#[test]
fn old_key_defaults_retry_attempts_is_read_with_notice() {
    let project = Project::new(&[CONFIG]);
    let set = ["config", "explain", "defaults.retry.max", "--set", "defaults.retry.attempts=2"];
    let output = project.vc(&set).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("defaults.retry.max = 2  (--set)"));
    assert!(
        said(&output).contains("--set 'defaults.retry.attempts' is now 'defaults.retry.max'; read as that")
            && !said(&output).contains("V1019"),
        "{}",
        said(&output)
    );
}

#[test]
fn check_and_every_command_print_the_env_notices_with_the_code_in_brackets() {
    let project = Project::new(&[CONFIG]);
    project.write(".env", "VC_PROFILE=dev\n");
    project.write("services/u/u.api.yaml", "apis:\n  - id: list\n    path: /u\n");
    project.write("services/u/u.test.yaml", "tests:\n  - id: listsU\n    call: u#list\n");
    let output = project.vc(&["check"]).output().unwrap();
    assert!(said(&output).contains("warning[V4020]: `VC_PROFILE` is set"), "{}", said(&output));
    for args in [&["plan"][..], &["config", "explain", "profiles"]] {
        let output = project.vc(args).output().unwrap();
        assert!(said(&output).contains("warning[V4020]:"), "{args:?}: {}", said(&output));
        assert!(!said(&output).contains("warning: V4020"), "{args:?}: {}", said(&output));
    }
}

#[test]
fn vc_defaults_retry_and_html_layout_are_read() {
    let project = Project::new(&[CONFIG]);
    let text = explain(&project, "defaults.retry.max", Some(("VC_DEFAULTS_RETRY", "3")));
    assert!(text.starts_with("defaults.retry.max = 3  (VC_DEFAULTS_RETRY)"), "{text}");
    let text = explain(&project, "reports.html.layout", Some(("VC_REPORTS_HTML_LAYOUT", "single")));
    assert!(text.contains("single") && text.contains("VC_REPORTS_HTML_LAYOUT"), "{text}");
}

#[test]
fn an_old_set_key_prints_a_notice_without_a_code() {
    let project = Project::new(&[CONFIG]);
    let set = ["config", "explain", "limits.concurrency", "--set", "defaults.concurrency=3"];
    let shown = said(&project.vc(&set).output().unwrap());
    assert!(
        shown.contains("warning: --set 'defaults.concurrency' is now 'limits.concurrency'; read as that"),
        "{shown}"
    );
}
