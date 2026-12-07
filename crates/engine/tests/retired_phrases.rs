//! No text a user reads cites a decision number: a string in the Rust sources, an explain page
//! and a schema description say what is true, not which row of the decision log said so. The
//! captures in the docs show what the binary prints now, not the messages it retired.

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use docs::{files_under, root, site_pages};
use support::Outcome;

/// Whether `item` is a decision number: `D` and two or three digits.
fn decision_item(item: &str) -> bool {
    let item = item.trim();
    item.strip_prefix('D')
        .is_some_and(|digits| (2..=3).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `line` has a decision number as an item inside parentheses: `(D139)`,
/// `(D139, D140)` or `(suggested, D955)`.
fn cites_a_decision(line: &str) -> bool {
    line.split('(').skip(1).any(|rest| rest.split(')').next().unwrap_or_default().split(',').any(decision_item))
}

/// The line numbers in `text` that hold a decision number inside parentheses.
fn cited_lines(text: &str) -> Vec<usize> {
    text.lines().enumerate().filter(|(_, line)| cites_a_decision(line)).map(|(index, _)| index + 1).collect()
}

/// Whether `path` holds tests, or generated code, which the scan leaves out.
fn left_out(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    !path.contains("/src/")
        || path.contains("/tests/")
        || path.contains("/gen/")
        || path.contains("/arch-tests/")
        || name == "tests.rs"
        || name.ends_with("_tests.rs")
}

/// The lines of Rust source in `text` that are not comments (a raw `doc = r"` attribute is one),
/// not a `reason =` attribute and come before the file's test module.
fn source_lines(text: &str) -> String {
    let mut kept = Vec::new();
    let mut raw_doc = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[cfg(test)]") {
            break;
        }
        let opens = trimmed.starts_with("doc = r\"") && !trimmed[8..].contains('"');
        let comment = trimmed.starts_with("//") || raw_doc || opens;
        raw_doc = (raw_doc || opens) && !(raw_doc && trimmed.trim_end().ends_with('"'));
        kept.push(if comment || line.contains("reason =") { "" } else { line });
    }
    kept.join("\n")
}

#[test]
fn no_decision_number_in_user_text() -> Outcome<()> {
    let mut cited = Vec::new();
    for path in files_under(&root().join("crates"), "rs")? {
        let shown = path.to_string_lossy().replace('\\', "/");
        if left_out(&shown) {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        cited.extend(cited_lines(&source_lines(&text)).into_iter().map(|line| format!("{shown}:{line}")));
    }
    for path in files_under(&root().join("crates/diagnostics/explain"), "md")? {
        let text = std::fs::read_to_string(&path)?;
        cited.extend(cited_lines(&text).into_iter().map(|line| format!("{}:{line}", path.display())));
    }
    for path in files_under(&root().join("schema"), "json")? {
        let text = std::fs::read_to_string(&path)?;
        cited.extend(cited_lines(&text).into_iter().map(|line| format!("{}:{line}", path.display())));
    }
    assert!(cited.is_empty(), "a decision number in user text:\n{}", cited.join("\n"));
    Ok(())
}

/// The fence languages that hold files, not a terminal: their blocks are not captures.
const FILE_LANGUAGES: [&str; 4] = ["yaml", "json", "ts", "js"];

/// A retired phrase: what it is called in a report, and whether a capture line holds it.
type Retired = (&'static str, fn(&str) -> bool);

/// The messages the binary no longer prints, which a capture must not show.
const RETIRED: [Retired; 11] = [
    ("an unknown api or test in quotes", |line| line.contains("unknown api \"") || line.contains("unknown test \"")),
    ("`a <key> needs` for a key now written in backticks", needs_a_quoted_word),
    ("`in <camelCase>` at the end of a line", ends_in_a_camel_word),
    ("a quoted `equals: `", |line| line.contains("\"equals: ")),
    ("`$lt <n> ms`", lt_with_a_unit),
    ("a certain `Replace with` fix", |line| line.contains("Replace with") && line.contains("(certain)")),
    ("a V2101 or V2103 message that starts with `${`", starts_with_a_template),
    ("`for profile <name>` at the end of a line", ends_in_a_profile),
    ("`: V5113: ` in a run warning", |line| line.contains(": V5113: ")),
    ("`` `vc demo stop` stops it `` at the end of a line", |line| {
        line.contains("vc demo stop") && line.trim_end().ends_with("stops it")
    }),
    (
        "the retired `✗` mark (`vc call` prints `✕`; `vc alerts test` still prints `✗ <channel> (rule N)`)",
        |line| line.contains('✗') && !line.contains("(rule "),
    ),
];

/// The keys whose shapes a message now names with the key in backticks (`poll` needs `every`); a
/// capture that still calls one `a poll` is old. Other nouns (`an api needs`, `a plugin needs`) are
/// what the binary prints.
const KEY_NOUNS: [&str; 22] = [
    "poll",
    "retry",
    "source",
    "cache",
    "cleanup",
    "skip",
    "history",
    "expect",
    "http",
    "graphql",
    "grpc",
    "sse",
    "tls",
    "paths",
    "limits",
    "secrets",
    "datasets",
    "reports",
    "redact",
    "thresholds",
    "backoff",
    "thinkTime",
];

/// Whether `line` has `a <key> needs ` or `an <key> needs ` followed by a backtick, for a key in
/// [`KEY_NOUNS`].
fn needs_a_quoted_word(line: &str) -> bool {
    line.match_indices(" needs `").any(|(at, _)| {
        let mut words = line[..at].split(' ').rev();
        let word = words.next().unwrap_or_default();
        let article = words.next().unwrap_or_default();
        KEY_NOUNS.contains(&word) && (article == "a" || article == "an")
    })
}

/// Whether `line` ends with `in <word>` where the word has a lower-case run, then a capital.
fn ends_in_a_camel_word(line: &str) -> bool {
    let line = line.trim_end();
    let Some((front, word)) = line.rsplit_once(' ') else { return false };
    let camel = word.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
        && word.chars().take_while(char::is_ascii_lowercase).count() > 0
        && word.chars().find(|ch| !ch.is_ascii_lowercase()).is_some_and(|ch| ch.is_ascii_uppercase());
    camel && (front == "in" || front.ends_with(" in"))
}

/// Whether `line` is a V2101 or V2103 message whose text starts with `${`.
fn starts_with_a_template(line: &str) -> bool {
    ["[V2101]: ${", "[V2103]: ${"].iter().any(|start| line.contains(start))
}

/// Whether `line` ends with `for profile ` and one word.
fn ends_in_a_profile(line: &str) -> bool {
    let words: Vec<&str> = line.trim_end().rsplitn(3, ' ').collect();
    words.len() == 3
        && words[1] == "profile"
        && words[2].ends_with("for")
        && words[0].chars().all(char::is_alphanumeric)
}

/// Whether `line` has `$lt`, a space, digits, a space and `ms`.
fn lt_with_a_unit(line: &str) -> bool {
    line.match_indices("$lt ").any(|(at, _)| {
        let rest = &line[at + 4..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        digits > 0 && rest[digits..].starts_with(" ms")
    })
}

/// The lines of `text` inside fenced blocks that are not files (`console`, `text`, `sh`, no
/// language), with their line numbers from 1.
fn capture_lines(text: &str) -> Vec<(usize, &str)> {
    let (mut open, mut capture, mut lines) = (false, false, Vec::new());
    for (at, line) in text.lines().enumerate() {
        if let Some(info) = line.trim_start().strip_prefix("```") {
            open = !open;
            let language = info.split_whitespace().next().unwrap_or_default();
            capture = open && !FILE_LANGUAGES.contains(&language);
        } else if open && capture {
            lines.push((at + 1, line));
        }
    }
    lines
}

/// The first word in backticks in `line`.
fn first_quoted(line: &str) -> Option<&str> {
    line.split('`').nth(1)
}

/// The lines of a capture that give a certain `Write` fix to a V4001 or V4004 word that does not
/// differ from the written word in case alone: such a rename is only suggested.
fn certain_renames(lines: &[(usize, &str)]) -> Vec<usize> {
    let (mut hits, mut word) = (Vec::new(), None);
    for (at, line) in lines {
        let header = line.trim_start().starts_with("warning[") || line.trim_start().starts_with("error[");
        if header {
            word = ["[V4001]", "[V4004]"].iter().any(|code| line.contains(code)).then(|| first_quoted(line)).flatten();
        }
        let written = line.split_once("Write `").and_then(|(_, rest)| rest.split('`').next());
        if let (Some(old), Some(new)) = (word, written)
            && line.contains("(certain)")
            && !old.eq_ignore_ascii_case(new)
        {
            hits.push(*at);
        }
    }
    hits
}

/// The captures in `text` that show a retired message, as `name:line (what)`.
fn retired_hits(name: &str, text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let lines = capture_lines(text);
    hits.extend(
        certain_renames(&lines)
            .into_iter()
            .map(|line| format!("{name}:{line} (a certain V4001 or V4004 rename that is not a case change)")),
    );
    for (line, content) in lines {
        for (what, held) in RETIRED {
            if held(content) {
                hits.push(format!("{name}:{line} ({what})"));
            }
        }
    }
    hits
}

/// The prose lines of `text` that cite a decision number, as `name:line`.
fn prose_decisions(name: &str, text: &str) -> Vec<String> {
    let prose: Vec<(usize, &str)> = docs::prose(text);
    prose.into_iter().filter(|(_, line)| !cited_lines(line).is_empty()).map(|(at, _)| format!("{name}:{at}")).collect()
}

/// The pages of the docs site, the skill and the README, and the design docs that hold captures.
fn capture_pages() -> Outcome<Vec<(String, String)>> {
    let mut pages = site_pages()?;
    for name in ["syntax-reference", "cli-workflow", "lld"] {
        pages.push((
            format!("docs/design/{name}.md"),
            std::fs::read_to_string(root().join(format!("docs/design/{name}.md")))?,
        ));
    }
    Ok(pages)
}

#[test]
fn no_retired_message_in_a_capture() -> Outcome<()> {
    let hits: Vec<String> = capture_pages()?.iter().flat_map(|(name, text)| retired_hits(name, text)).collect();
    assert!(hits.is_empty(), "a retired message in a capture:\n{}", hits.join("\n"));
    Ok(())
}

/// Phrases no page says anywhere, in a capture, a table or prose: an install recipe that pins the
/// `v0.1.0` tag or calls it the stable release, and the retired `a load needs` message.
const ANYWHERE: [&str; 3] = ["--tag v0.1.0", "This installs the stable release", "a load needs"];

/// The pages and sources that must not name a tag `v0.1.0` to install: no tagged release carries
/// this language, so every recipe builds `master`.
fn install_texts() -> Outcome<Vec<(String, String)>> {
    let mut pages = site_pages()?;
    pages
        .push(("site/src/lib/install.ts".to_owned(), std::fs::read_to_string(root().join("site/src/lib/install.ts"))?));
    Ok(pages)
}

/// The paragraphs of `text` in which `vc check --fix` is said to rename or to apply a rename, with
/// no word about case: only a case-only rename is certain, so `--fix` applies no other.
fn fix_renames(name: &str, text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let mut start = 0;
    for block in text.split("\n\n") {
        let flat = block.replace('\n', " ");
        let says = [
            "--fix` renames the api",
            "--fix` renames the test",
            "--fix` applies the rename",
            "Rename every ID that breaks",
        ]
        .iter()
        .any(|phrase| flat.contains(phrase));
        if says && !flat.contains("case") && !flat.contains("suggested") {
            hits.push(format!("{name}:{}", text[..start].lines().count() + 1));
        }
        start += block.len() + 2;
    }
    hits
}

#[test]
fn no_retired_phrase_anywhere_and_no_blanket_fix_rename_on_a_page() -> Outcome<()> {
    let mut hits = Vec::new();
    for (name, text) in install_texts()? {
        for (at, line) in text.lines().enumerate() {
            hits.extend(
                ANYWHERE
                    .iter()
                    .filter(|phrase| line.contains(**phrase))
                    .map(|phrase| format!("{name}:{} (`{phrase}`)", at + 1)),
            );
        }
        hits.extend(
            fix_renames(&name, &text).into_iter().map(|at| format!("{at} (`--fix` renames with no word about case)")),
        );
    }
    assert!(hits.is_empty(), "a retired phrase or an overstated `--fix` rename:\n{}", hits.join("\n"));
    Ok(())
}

#[test]
fn no_decision_number_in_site_prose() -> Outcome<()> {
    let hits: Vec<String> = site_pages()?.iter().flat_map(|(name, text)| prose_decisions(name, text)).collect();
    assert!(hits.is_empty(), "a decision number in prose:\n{}", hits.join("\n"));
    Ok(())
}

#[test]
fn each_retired_phrase_is_caught_in_a_capture_and_left_alone_in_a_file() {
    let page = "```console\nerror[V2003]: unknown api \"users#x\"\nerror: a poll needs `every`\nx: $lt 5 ms\n```\n\n```yaml\nunknown api \"x\"\n```\n";
    let hits = retired_hits("p", page);
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert!(hits[0].starts_with("p:2 ") && hits[1].starts_with("p:3 ") && hits[2].starts_with("p:4 "));
    assert!(!needs_a_quoted_word("error[V1005]: an api needs `id`") && !needs_a_quoted_word("`poll` needs `every`"));
    assert!(ends_in_a_camel_word("sent in getsUser") && !ends_in_a_camel_word("sent in users"));
    assert_eq!(retired_hits("p", "```text\nReplace with `x` (certain)\nWrite `x` (certain)\n```\n").len(), 1);
    assert_eq!(retired_hits("p", "```console\nexpected \"equals: 5\"\n```\n").len(), 1);
}

#[test]
fn a_decision_number_in_prose_is_found_but_not_in_a_block() {
    assert_eq!(prose_decisions("p", "text (D856) more\n```yaml\n# (D12)\n```\n"), vec!["p:1"]);
}

#[test]
fn the_round_six_patterns_catch_the_lines_they_retired() {
    let page = "```console\nerror[V2101]: ${var.nope} is used but never set\nwarning: x for profile dev\nwarning: cache: V5113: no cache key\ndemo running on http://localhost:7421; `vc demo stop` stops it\n✗ status: expected\n```\n";
    assert_eq!(retired_hits("p", page).len(), 5, "{:?}", retired_hits("p", page));
    assert!(ANYWHERE.iter().any(|phrase| "| V1005 | ``a load needs `stages` `` |".contains(phrase)));
    assert!(!ends_in_a_profile("for profile dev (default)") && ends_in_a_profile("no baseUrl for profile dev"));
    let rename = "```console\nwarning[V4001]: test ID `getUser` is not a verb\n  = fix: Write `getsUser` (certain)\nwarning[V4001]: test ID `GetUser` is not camelCase\n  = fix: Write `getUser` (certain)\n```\n";
    assert_eq!(retired_hits("p", rename).len(), 1, "{:?}", retired_hits("p", rename));
    assert_eq!(fix_renames("p", "`vc check --fix` renames the api").len(), 1);
    assert_eq!(fix_renames("p", "`vc check --fix` renames the api when the case differs").len(), 0);
    assert!(
        cites_a_decision("text (D856)")
            && cites_a_decision("text (D139, D140)")
            && cites_a_decision("(suggested, D955)")
    );
    assert!(
        !cites_a_decision("a D955 outside")
            && !cites_a_decision("(Dec 5)")
            && !cites_a_decision("(\"it leaves D435 out\", x)")
    );
}
