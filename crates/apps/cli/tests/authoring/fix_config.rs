//! The renamed config keys (D877, D878, D879, D881): `vc check` reads each old spelling as the
//! new one and warns with V1019, and `vc check --fix` writes the new ones so the project checks clean.

use crate::{Project, checks_clean, said};

const OLD_CONFIG: (&str, &str) = (
    "vibranium.config.yaml",
    concat!(
        "syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\n",
        "defaults:\n  timeout: 5s\n  concurrency: 4\n  perHost: 2\n",
        "profiles:\n  - id: dev\n    default: true\n",
        "history:\n  bodies: failures\n  keep: 10\n",
        "alerts:\n  - on: [failure, recovery]\n    notify:\n      - slack: {webhook: 'https://hooks.example/s'}\n",
        "schedules:\n  - id: nightly\n    cron: '0 2 * * *'\n    selector: [users]\n    profile: dev\n",
    ),
);

#[test]
fn the_old_config_spellings_warn_and_check_still_passes() {
    let project = Project::new(&[OLD_CONFIG]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert_eq!(output.status.code(), Some(0), "an old spelling is a warning\n{shown}");
    for old in ["`keep` is now `keepRuns`", "`selector` is now `selectors`", "`profile` is now `profiles`"] {
        assert!(shown.contains(old), "{old}\n{shown}");
    }
    assert!(shown.contains("`defaults` is written another way now"), "{shown}");
}

#[test]
fn fix_writes_the_new_spellings_and_the_project_checks_clean() {
    let project = Project::new(&[OLD_CONFIG]);
    project.vc(&["check", "--fix", "--yes"]).assert().code(0);
    let config = project.read(OLD_CONFIG.0);
    for new in
        ["limits:", "connectionsPerHost: 2", "bodies: failed", "keepRuns: 10", "selectors:", "profiles: dev", "url:"]
    {
        assert!(config.contains(new), "{new}\n{config}");
    }
    for gone in ["perHost", "failures", "keep:", "selector:", "webhook", "failure,"] {
        assert!(!config.contains(gone), "{gone}\n{config}");
    }
    checks_clean(&project);
}

#[test]
fn a_reporter_plugin_named_like_a_built_in_format_is_refused() {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nplugins:\n  - id: junit\n    source: path:plugins/report\n";
    let project = Project::new(&[("vibranium.config.yaml", config)]);
    let output = project.vc(&["check"]).output().unwrap();
    let shown = said(&output);
    assert!(!output.status.success(), "{shown}");
    assert!(shown.contains("V2006") && shown.contains("`junit` is a built-in report format"), "{shown}");
}

#[test]
fn a_camel_case_profile_is_fine_and_a_capitalised_one_is_warned() {
    let ok = "syntaxVersion: 2\nprofiles:\n  - id: euWest\n    default: true\n";
    checks_clean(&Project::new(&[("vibranium.config.yaml", ok)]));
    let bad = ok.replace("euWest", "EuWest");
    let output = Project::new(&[("vibranium.config.yaml", &bad)]).vc(&["check"]).output().unwrap();
    assert!(said(&output).contains("V4004") && said(&output).contains("is not camelCase"), "{}", said(&output));
}

/// `retry.attempts` sits inside the `defaults` block that the move of the run caps rewrites, so
/// the first pass cannot take both edits; the run goes on until nothing is left to fix.
const NESTED: (&str, &str) = (
    "vibranium.config.yaml",
    concat!(
        "syntaxVersion: 2\nvars: {baseUrl: 'http://x'}\n",
        "defaults:\n  timeout: 5s\n  concurrency: 4\n  retry:\n    attempts: 2\n    delay: 500ms\n",
        "profiles:\n  - id: dev\n    default: true\n",
    ),
);

#[test]
fn one_fix_run_reaches_a_fixpoint_and_keeps_block_style() {
    let project = Project::new(&[NESTED]);
    let output = project.vc(&["check", "--fix", "--yes"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let config = project.read(NESTED.0);
    assert!(config.contains("retry:\n    max: 2\n    delay: 500ms\n"), "{config}");
    assert!(config.contains("limits:\n  concurrency: 4\n"), "a block stays a block:\n{config}");
    assert!(!config.contains("attempts") && !config.contains('{') || config.contains("vars: {"), "{config}");
    checks_clean(&project);
}
