//! No text a user reads cites a decision number: a string in the Rust sources, an explain page
//! and a schema description say what is true, not which row of the decision log said so.

#[path = "support/docs.rs"]
mod docs;
#[allow(dead_code)]
mod support;

use docs::{files_under, root};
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
