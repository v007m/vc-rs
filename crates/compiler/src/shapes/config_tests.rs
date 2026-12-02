//! The old spellings of the config's run limits, schedules, history, alerts and channels (D877,
//! D878, D879, D881): each is read as the new one, reported as V1019, and the fix gives a file with
//! none.

use vc_diagnostics::{Code, Diagnostics, TextEdit};
use vc_model::{FileKind, SourceFileId};
use vc_parser::{Document, Syntax};

use crate::{migrate, shape_check, shapes};

fn migrated(text: &str) -> (vc_parser::Node, Diagnostics) {
    let (root, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, text);
    let mut root = root.unwrap();
    let found = migrate::run(&mut root, shapes::root(FileKind::Config), (text, Syntax::Yaml));
    (root, found)
}

/// `text` with every fix applied, and what is left to report afterwards.
fn fixed(text: &str) -> (String, Vec<Code>) {
    let (_, found) = migrated(text);
    assert!(found.iter().all(|d| d.code == Code::V1019 && d.fixes.first().is_some_and(|fix| fix.certain)), "{found:?}");
    let edits: Vec<TextEdit> = found.iter().flat_map(|d| d.fixes[0].edits.clone()).collect();
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, text).unwrap();
    let text = document.apply(&edits).unwrap().text().to_owned();
    let (root, again) = migrated(&text);
    let walk = shape_check::check(&root, shapes::root(FileKind::Config));
    let left = again.iter().map(|d| d.code).chain(walk.diagnostics.iter().map(|d| d.code));
    (text, left.collect())
}

const HEAD: &str = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n";

#[test]
fn the_run_caps_move_to_limits_and_the_rest_of_defaults_stays() {
    let old = format!("{HEAD}defaults:\n  timeout: 5s\n  concurrency: 4\n  perHost: 2\n");
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("defaults: {timeout: 5s}"), "{text}");
    assert!(text.contains("limits: {concurrency: 4, connectionsPerHost: 2}"), "{text}");
    assert!(!text.contains("perHost"), "{text}");
}

#[test]
fn a_defaults_with_only_caps_goes_away_and_limits_is_not_old() {
    let (text, left) = fixed(&format!("{HEAD}defaults:\n  concurrency: 4\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("limits: {concurrency: 4}") && !text.contains("defaults"), "{text}");
    let new = format!("{HEAD}defaults: {{timeout: 5s}}\nlimits: {{concurrency: 4, hookThreads: 2}}\n");
    assert!(migrated(&new).1.is_empty());
}

#[test]
fn hook_threads_move_alone() {
    let (text, left) = fixed(&format!("{HEAD}hooks:\n  threads: 4\n"));
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("limits: {hookThreads: 4}"), "{text}");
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
fn slack_and_teams_take_url_and_other_channels_stay() {
    let old = format!(
        "{HEAD}alerts:\n  - notify:\n      - slack: {{channel: '#qa', webhook: '${{secret.HOOK}}'}}\n      - teams: {{webhook: 'https://t.example/x'}}\n      - webhook: {{url: 'https://h.example/x'}}\n"
    );
    let (text, left) = fixed(&old);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("slack: {channel: \"#qa\", url: ${secret.HOOK}}") || text.contains("url: "), "{text}");
    assert!(!text.contains("webhook: \"") && !text.contains("webhook: ${"), "{text}");
    assert!(
        text.contains("webhook: {url: \"https://h.example/x\"}")
            || text.contains("webhook: {url: https://h.example/x}"),
        "{text}"
    );
    let (root, _) = migrated(&old);
    let channel = &root.get("alerts").unwrap().items()[0].get("notify").unwrap().items()[0];
    assert!(channel.get("slack").unwrap().get("url").is_some());
}
