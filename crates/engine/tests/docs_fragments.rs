//! A YAML fragment on the docs site or in the skill whose top-level keys name a file kind is
//! compiled as a file of that kind, and must not be about a renamed key (V1019), a hidden example
//! column (V4019) or a matcher in a literal object (V2217). A fragment is a block that does not
//! name its file and is not an excerpt: a list, an indented block, or one with a `...` line is
//! left out, as are blocks marked `skip` or `wrong`. The kind is the one whose root keys
//! (`vc_compiler::keys_at`) hold every key of the block.

#[path = "support/docs.rs"]
mod docs;
mod support;

use docs::{checked, excerpt, named_path, site_pages, wrong};
use support::Outcome;
use vc_diagnostics::Code;
use vc_model::FileKind;

/// The codes a fragment must not report.
const CODES: [Code; 3] = [Code::V1019, Code::V4019, Code::V2217];

/// The kinds a fragment can be of, with the path it is compiled at.
const KINDS: [(FileKind, &str); 4] = [
    (FileKind::Config, support::CONFIG_PATH),
    (FileKind::Api, "services/frag/frag.api.yaml"),
    (FileKind::Test, "services/frag/frag.test.yaml"),
    (FileKind::Load, "services/frag/frag.load.yaml"),
];

/// The keys at the top level of `text`: unindented `key:` lines.
fn top_keys(text: &str) -> Vec<String> {
    let key = |line: &str| {
        let (name, _) = line.split_once(':')?;
        let plain = !name.is_empty() && name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
        plain.then(|| name.to_owned())
    };
    text.lines().filter(|line| !line.starts_with([' ', '\t', '#', '-'])).filter_map(key).collect()
}

/// The path of the kind whose root keys, and old spellings of root keys, hold all of the keys of
/// `text`, when exactly one does. A key that is no root key is held when the compiler reports it
/// as V1019 (an old spelling) in a file of that kind.
fn path_for(text: &str) -> Option<&'static str> {
    let keys = top_keys(text);
    if keys.is_empty() {
        return None;
    }
    let holds = |(kind, path): &&(FileKind, &str)| {
        let roots: Vec<String> = vc_compiler::keys_at(*kind, &[]).into_iter().map(|key| key.name).collect();
        let unknown: Vec<&String> = keys.iter().filter(|key| !roots.contains(key)).collect();
        unknown.is_empty() || old_spellings(path, text).is_some_and(|old| unknown.iter().all(|key| old.contains(*key)))
    };
    let mut kinds = KINDS.iter().filter(holds);
    let (_, path) = kinds.next()?;
    kinds.next().is_none().then_some(*path)
}

/// The keys the compiler reports as V1019 when `text` is the file at `path`.
fn old_spellings(path: &str, text: &str) -> Option<Vec<String>> {
    let files = [(path.to_owned(), file_for(path, text))];
    let report = support::check(&files).ok()?;
    let old: Vec<&str> = report
        .diagnostics
        .iter()
        .filter(|found| found.code == Code::V1019)
        .map(|found| found.message.as_str())
        .collect();
    Some(
        top_keys(text)
            .into_iter()
            .filter(|key| old.iter().any(|message| message.contains(&format!("`{key}`"))))
            .collect(),
    )
}

/// `text` as a project file of its kind, its `...` lines dropped, a config given the keys it must
/// have.
fn file_for(path: &str, text: &str) -> String {
    let kept: String =
        text.lines().filter(|line| line.trim() != "...").fold(String::new(), |all, line| all + line + "\n");
    if path != support::CONFIG_PATH {
        return kept;
    }
    let has = |key: &str| top_keys(&kept).iter().any(|found| found == key);
    let mut config = kept.clone();
    for key in ["syntaxVersion", "profiles"] {
        if !has(key) {
            config += &support::CONFIG
                .lines()
                .skip_while(|line| !line.starts_with(key))
                .take_while(|line| line.starts_with(key) || line.starts_with(' '))
                .fold(String::new(), |all, line| all + line + "\n");
        }
    }
    config
}

/// The diagnostics among [`CODES`] that `check` reports on the fragment `text`; none when its keys name
/// no one kind.
fn reported(text: &str) -> Outcome<Vec<String>> {
    let Some(path) = path_for(text) else { return Ok(Vec::new()) };
    let files = [(path.to_owned(), file_for(path, text))];
    let report = support::check(&files)?;
    let found = report.diagnostics.iter().filter(|found| CODES.contains(&found.code));
    Ok(found.map(|found| format!("{} {}", found.code, found.message)).collect())
}

/// The fragments of `page`: (line, text).
fn fragments(page: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (_, heading, block) in support::blocks(page).into_iter().filter(|(_, _, block)| checked(block)) {
        let text = format!("{}\n{}", block.first, block.body);
        if !block.info.starts_with("yaml") || wrong(&block) || named_path(&heading, &block).is_some() {
            continue;
        }
        if !excerpt(&text) {
            found.push((block.line, text));
        }
    }
    found
}

#[test]
fn a_fragment_that_names_a_kind_has_no_renamed_key_hidden_column_or_literal_matcher() -> Outcome<()> {
    let mut problems = Vec::new();
    let pages = site_pages()?;
    assert!(!pages.is_empty(), "no pages found");
    for (name, page) in &pages {
        for (line, text) in fragments(page) {
            let codes = reported(&text)?;
            if !codes.is_empty() {
                problems.push(format!("{name}:{line}: {codes:?}\n{text}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

#[test]
fn the_guard_reads_the_kind_from_the_keys_and_catches_a_renamed_key() -> Outcome<()> {
    assert_eq!(path_for("apis:\n  - id: a\n"), Some("services/frag/frag.api.yaml"));
    assert_eq!(path_for("tests:\n  - id: a\n"), Some("services/frag/frag.test.yaml"));
    assert_eq!(path_for("apis:\n  - id: a\ntests: []\n"), None, "two kinds' keys");
    assert_eq!(path_for("- id: a\n"), None);
    let old = "apis:\n  - id: lists\n    path: /a\n    http:\n      retry: {attempts: 2}\n";
    let found = reported(old)?;
    assert!(found.len() == 1 && found[0].starts_with("V1019"), "`attempts` is now `max`: {found:?}");
    assert_eq!(reported(&old.replace("attempts", "max"))?, Vec::<String>::new());
    let page = format!("```yaml\n{old}```\n\n```yaml skip\n{old}```\n\n```yaml wrong\n{old}```\n");
    assert_eq!(fragments(&page).len(), 1, "skip and wrong blocks are left out");
    Ok(())
}

#[test]
fn a_fragment_with_an_old_spelling_of_a_root_key_is_still_classified_and_caught() -> Outcome<()> {
    let old = "hooks:\n  threads: 4\n";
    assert_eq!(path_for(old), Some(support::CONFIG_PATH), "`hooks` is the old `limits.hookThreads`");
    let found = reported(old)?;
    assert!(found.len() == 1 && found[0].starts_with("V1019"), "{found:?}");
    assert_eq!(path_for("hooks:\n  threads: 4\nreports: {}\n"), Some(support::CONFIG_PATH));
    assert_eq!(path_for("nonsense:\n  a: 1\n"), None);
    Ok(())
}
