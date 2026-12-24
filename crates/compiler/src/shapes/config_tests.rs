//! The old spellings of the config's run limits, schedules, history, alerts and channels (D877,
//! D878, D879, D881): each is read as the new one, reported as V1019, and the fix gives a file with
//! none.

use vc_diagnostics::{Code, Diagnostics};
use vc_model::FileKind;
use vc_parser::Syntax;

use crate::shapes::migrated_tests;

fn migrated(text: &str) -> (vc_parser::Node, Diagnostics) {
    migrated_tests::migrated(FileKind::Config, text)
}

fn fixed(text: &str) -> (String, Vec<Code>) {
    migrated_tests::fixed(FileKind::Config, text)
}

const HEAD: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";

#[test]
fn the_run_caps_move_to_limits_and_the_rest_of_defaults_stays() {
    let old = format!("{HEAD}defaults:\n  timeout: 5s\n  concurrency: 4\n  perHost: 2\n");
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("defaults:\n  timeout: 5s\n"), "{text}");
    assert!(text.contains("limits:\n  concurrency: 4\n  connectionsPerHost: 2\n"), "{text}");
    assert!(!text.contains("perHost"), "{text}");
}

#[test]
fn a_defaults_with_only_caps_goes_away_and_limits_is_not_old() {
    let (text, left) = fixed(&format!("{HEAD}defaults:\n  concurrency: 4\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("limits:\n  concurrency: 4\n") && !text.contains("defaults"), "{text}");
    let new = format!("{HEAD}defaults: {{timeout: 5s}}\nlimits: {{concurrency: 4, hookThreads: 2}}\n");
    assert!(migrated(&new).1.is_empty());
}

/// A `defaults` whose every key moves is renamed in place, so its comments and blank lines stay.
#[test]
fn a_defaults_with_only_caps_keeps_its_comments_and_blank_lines() {
    let block = "  # the run caps\n  concurrency: 4\n\n  # one host at a time\n  perHost: 2\n";
    let (text, left) = fixed(&format!("{HEAD}defaults:\n{block}"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.ends_with(&format!("limits:\n{}", block.replace("perHost", "connectionsPerHost"))), "{text}");
}

#[test]
fn hook_threads_move_alone() {
    let (text, left) = fixed(&format!("{HEAD}hooks:\n  threads: 4\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("limits:\n  hookThreads: 4\n"), "{text}");
}

#[test]
fn caps_and_hook_threads_merge_into_one_limits_whatever_the_order() {
    for old in [
        "defaults:\n  timeout: 5s\n  concurrency: 4\nhooks:\n  threads: 2\n",
        "hooks:\n  threads: 2\ndefaults:\n  timeout: 5s\n  concurrency: 4\n",
        "defaults:\n  concurrency: 4\nhooks:\n  threads: 2\n",
    ] {
        let (text, left) = fixed(&format!("{HEAD}{old}"));
        assert!(left.is_empty(), "{left:?}\n{text}");
        assert_eq!(text.matches("limits").count(), 1, "{text}");
        assert!(text.contains("concurrency: 4") && text.contains("hookThreads: 2"), "{text}");
        assert!(!text.contains("hooks") && !text.contains("threads: 2\n"), "{text}");
    }
}

#[test]
fn schedule_selector_and_profile_are_plural_now() {
    let old =
        format!("{HEAD}schedules:\n  - id: nightly\n    cron: '0 2 * * *'\n    selector: [users]\n    profile: dev\n");
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("selectors: [users]") && text.contains("profiles: dev"), "{text}");
}

#[test]
fn history_words_and_alert_triggers_are_participles_now() {
    let old = format!(
        "{HEAD}history:\n  bodies: failures\n  keep: 10\nalerts:\n  - on: [failure, blocked, recovery, threshold]\n    notify: []\n"
    );
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("bodies: failed") && text.contains("keepRuns: 10"), "{text}");
    assert!(text.contains("on: [failed, blocked, recovered, thresholdBreached]"), "{text}");
    let new = format!("{HEAD}history:\n  bodies: failed\nalerts:\n  - id: a\n    enabled: false\n    on: [flaky]\n");
    assert!(migrated(&new).1.is_empty());
}

#[test]
fn alert_words_are_not_repeated() {
    let old = format!("{HEAD}alerts:\n  - on: [failed, failure, blocked, failure]\n    notify: []\n");
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("on: [failed, blocked]"), "{text}");
}

#[test]
fn slack_and_teams_take_url_and_other_channels_stay() {
    let old = format!(
        "{HEAD}alerts:\n  - notify:\n      - slack: {{channel: '#qa', webhook: '${{secret.HOOK}}'}}\n      - teams: {{webhook: 'https://t.example/x'}}\n      - webhook: {{url: 'https://h.example/x'}}\n"
    );
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("slack:\n          channel: \"#qa\"\n          url: ${secret.HOOK}\n"), "{text}");
    assert!(!text.contains("webhook: \"") && !text.contains("webhook: ${"), "{text}");
    assert!(text.contains("webhook:\n          url: https://h.example/x\n"), "{text}");
    let (root, _) = migrated(&old);
    let channel = &root.get("alerts").unwrap().items()[0].get("notify").unwrap().items()[0];
    assert!(channel.get("slack").unwrap().get("url").is_some());
}

/// The shape-check diagnostics of a config `text`.
fn shape_codes(text: &str) -> Vec<Code> {
    let (root, _) = migrated(text);
    crate::shape_check::check(&root, crate::shapes::root(FileKind::Config)).diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn alerts_profiles_and_on_take_one_text() {
    let one = format!("{HEAD}alerts:\n  - id: nightly\n    profiles: dev\n    on: failed\n    notify: []\n");
    assert_eq!(shape_codes(&one), []);
    let many =
        format!("{HEAD}alerts:\n  - id: nightly\n    profiles: [dev]\n    on: [failed, flaky]\n    notify: []\n");
    assert_eq!(shape_codes(&many), []);
    let wrong = format!("{HEAD}alerts:\n  - id: nightly\n    on: exploded\n    notify: []\n");
    assert_eq!(shape_codes(&wrong), [Code::V2302]);
}

#[test]
fn tls_clients_profiles_take_one_text() {
    let one = format!(
        "{HEAD}http:\n  tls:\n    clients:\n      - id: partner\n        profiles: dev\n        pkcs12: a.p12\n"
    );
    assert_eq!(shape_codes(&one), []);
}

fn underlined(text: &str, found: &vc_diagnostics::Diagnostic) -> String {
    text[found.primary.span.byte_range()].to_owned()
}

#[test]
fn slack_webhook_v1019_underlines_webhook_and_names_url() {
    let old = format!("{HEAD}alerts:\n  - id: a\n    notify: [{{slack: {{webhook: 'https://h.example/x'}}}}]\n");
    let (_, found) = migrated(&old);
    let found = found.iter().next().unwrap();
    assert_eq!(found.message, "`webhook` is now `url`");
    assert_eq!(underlined(&old, found), "webhook");
    assert_eq!(found.help, ["write `notify: [{slack: {url: https://h.example/x}}]`"]);
    assert_eq!(found.help[0].to_lowercase(), found.fixes[0].title.to_lowercase());
}

#[test]
fn defaults_move_help_equals_its_fix() {
    let old = format!("{HEAD}defaults:\n  concurrency: 4\nhooks:\n  threads: 2\n");
    let (_, found) = migrated(&old);
    assert_eq!(found.iter().count(), 2);
    for found in found.iter() {
        assert!(found.help[0].contains("hookThreads: 2"), "{:?}", found.help);
        assert_eq!(found.help[0].to_lowercase(), found.fixes[0].title.to_lowercase());
    }
}

#[test]
fn caps_and_hook_threads_in_a_json_config_merge_into_one_help_written_by_hand() {
    let text = r#"{"syntaxVersion": 2, "profiles": [{"id": "dev", "default": true}], "defaults": {"concurrency": 4}, "hooks": {"threads": 2}}"#;
    let (_, found) = migrated_tests::migrated_as(Syntax::Json, FileKind::Config, text);
    assert_eq!(found.iter().count(), 2);
    for found in found.iter() {
        assert!(found.fixes.is_empty(), "{:?}", found.fixes);
        assert_eq!(found.help, [r#"write `"limits": {"concurrency": 4, "hookThreads": 2}` by hand"#]);
    }
}

#[test]
fn a_rename_inside_a_moved_defaults_underlines_its_key() {
    let old = format!("{HEAD}defaults:\n  concurrency: 4\n  retry: {{attempts: 1}}\n");
    let (_, found) = migrated(&old);
    let nested = found.iter().find(|found| found.message.contains("attempts")).unwrap();
    assert_eq!(underlined(&old, nested), "attempts");
}
