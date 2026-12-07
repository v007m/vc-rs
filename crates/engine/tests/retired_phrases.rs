//! No text a user reads cites a decision number: a string in the Rust sources, an explain page
//! and a schema description say what is true, not which row of the decision log said so. The
//! captures in the docs show what the binary prints now, not the messages it retired.

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use docs::{files_under, root, site_pages};
use support::Outcome;

/// The line numbers in `text` that hold `(D` and digits and `)`.
fn cited_lines(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let hit = line.match_indices("(D").any(|(at, _)| {
            let digits = line[at + 2..].bytes().take_while(u8::is_ascii_digit).count();
            digits > 0 && line[at + 2 + digits..].starts_with(')')
        });
        if hit {
            found.push(index + 1);
        }
    }
    found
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

/// The lines of Rust source in `text` that are not comments, not a `reason =` attribute and
/// come before the file's test module.
fn source_lines(text: &str) -> String {
    let mut kept = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[cfg(test)]") {
            break;
        }
        let comment = trimmed.starts_with("//");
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
const RETIRED: [Retired; 6] = [
    ("an unknown api or test in quotes", |line| line.contains("unknown api \"") || line.contains("unknown test \"")),
    ("`a <key> needs` for a key now written in backticks", needs_a_quoted_word),
    ("`in <camelCase>` at the end of a line", ends_in_a_camel_word),
    ("a quoted `equals: `", |line| line.contains("\"equals: ")),
    ("`$lt <n> ms`", lt_with_a_unit),
    ("a certain `Replace with` fix", |line| line.contains("Replace with") && line.contains("(certain)")),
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
        && word.chars().skip_while(char::is_ascii_lowercase).next().is_some_and(|ch| ch.is_ascii_uppercase());
    camel && (front == "in" || front.ends_with(" in"))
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

/// The captures in `text` that show a retired message, as `name:line (what)`.
fn retired_hits(name: &str, text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (line, content) in capture_lines(text) {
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
    assert!(retired_hits("p", "```text\nReplace with `x` (certain)\nWrite `x` (certain)\n```\n").len() == 1);
    assert!(retired_hits("p", "```console\nexpected \"equals: 5\"\n```\n").len() == 1);
}

#[test]
fn a_decision_number_in_prose_is_found_but_not_in_a_block() {
    assert_eq!(prose_decisions("p", "text (D856) more\n```yaml\n# (D12)\n```\n"), vec!["p:1"]);
}
