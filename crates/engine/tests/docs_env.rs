//! The environment variables and `--set` keys the docs name exist: `VIB_` appears only on the
//! pages that explain the move to `VC_`, every `VC_*` name is one vc reads, and every
//! `--set <key>` is a setting key (or a `vars.` one).

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use docs::site_pages;
use support::Outcome;

/// The pages that may write `VIB_`: they explain the old names and V4018.
const MIGRATION_PAGES: [&str; 5] = [
    "site/src/content/docs/reference/cli/check.mdx",
    "site/src/content/docs/reference/cli/index.mdx",
    "site/src/content/docs/reference/config/vc-variables.mdx",
    "site/src/content/docs/reference/diagnostics/v4018.mdx",
    "site/src/content/docs/reference/diagnostics/index.mdx",
];

/// The words in `text` that start with `prefix`, each as one run of name characters.
fn words<'a>(text: &'a str, prefix: &str) -> Vec<&'a str> {
    let name = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    let found = text.match_indices(prefix).filter(|(at, _)| !text[..*at].ends_with(name));
    found.map(|(at, _)| text[at..].split(|ch: char| !name(ch)).next().unwrap_or_default()).collect()
}

/// The `VC_*` names in `text` that vc does not read, but for `VC_PROFILE`, which it gives Varlock;
/// a name ending in `_` is a prefix being described (`VC_VAR_<name>`, `VC_DEFAULTS_*`).
fn unread(text: &str) -> Vec<&str> {
    let named: Vec<&str> = words(text, "VC_")
        .into_iter()
        .filter(|word| !word.ends_with('_') && *word != vc_model::PROFILE_VARIABLE)
        .collect();
    let unread = vc_adapter_system::unread_vc_names(named.iter().copied());
    named.into_iter().filter(|word| unread.iter().any(|name| name == word)).collect()
}

/// Whether `key` is a setting, or the group of them its short form stands for (`defaults.retry`).
fn known(keys: &[&str], key: &str) -> bool {
    let group = format!("{key}.");
    keys.contains(&key) || (key.contains('.') && keys.iter().any(|name| name.starts_with(&group)))
}

/// The keys written after `--set` in `text` that no setting has.
fn unknown_keys(text: &str) -> Vec<&str> {
    let keys: Vec<&str> = vc_engine::setting_keys().collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let next_fails = lines.get(at + 1).is_some_and(|next| next.trim_start().starts_with("error:"));
        let shown_failing = next_fails || line.contains("is now '") || line.contains("is now `");
        for (start, _) in line.match_indices("--set ").filter(|_| !shown_failing) {
            let mut key = line[start + 6..]
                .split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '<' | '>')));
            let key = key.next().unwrap_or_default();
            let placeholder = key.starts_with('<') || key == "key";
            if !key.is_empty() && !placeholder && !key.starts_with("vars.") && !known(&keys, key) {
                found.push(key);
            }
        }
    }
    found
}

#[test]
fn vib_is_written_only_on_the_migration_pages() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        if !MIGRATION_PAGES.contains(&name.as_str()) && page.contains("VIB_") {
            problems.push(format!("{name}: writes `VIB_`, which only the migration pages may"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn every_vc_name_in_the_docs_is_one_vc_reads() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        problems
            .extend(unread(&page).into_iter().map(|word| format!("{name}: `{word}` is not a `VC_*` name vc reads")));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn every_set_key_in_the_docs_is_a_setting() -> Outcome<()> {
    let mut problems = Vec::new();
    for (name, page) in site_pages()? {
        problems
            .extend(unknown_keys(&page).into_iter().map(|key| format!("{name}: `--set {key}` is not a setting key")));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn the_env_guards_catch_what_they_name() {
    assert_eq!(
        unread("`VC_PROFILE`, `VC_TYPO`, `VC_PROFILES`, VC_VAR_region, `VC_VAR_<name>`, VC_REPORTS_*, xVC_NOPE"),
        vec!["VC_TYPO"]
    );
    assert_eq!(unread("VC_DEFAULTS_TMEOUT=5s"), vec!["VC_DEFAULTS_TMEOUT"]);
    let text = "vc run --set defaults.timeout=5s --set vars.x=1 --set <key>=v --set defaults.foo=1";
    assert_eq!(unknown_keys(text), vec!["defaults.foo"]);
    assert!(unknown_keys("$ vc run --set defaults.foo=1\nerror: --set: not a setting").is_empty(), "a shown failure");
    assert!(unknown_keys("--set defaults.retry=2 and --set defaults.retry.max=1").is_empty(), "a group's short form");
    assert_eq!(unknown_keys("--set defaults=2 --set defaults.re=1"), vec!["defaults", "defaults.re"]);
    let old = "`--set defaults.old=1` prints ``--set `defaults.old` is now `defaults.new` ``";
    assert_eq!(unknown_keys(old), Vec::<&str>::new(), "the notice for an old key");
}
