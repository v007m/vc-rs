//! `vc run --by-tag <ns>`: the run's instances per tag, after the totals (D1452, D1490).

use std::io::Write;

use vc_engine::{TagRollup, TagRow};

use crate::stdout;

/// Prints each rollup: a header, then one line per tag. Display only.
pub fn print(rollups: &[TagRollup]) {
    let mut out = stdout::out();
    for rollup in rollups {
        let _ = writeln!(out, "{}", lines(rollup).join("\n"));
    }
}

/// The lines of one rollup: `by tag (owasp)`, then each tag with its title, its tests, its
/// instances and their counts as every surface words them.
fn lines(rollup: &TagRollup) -> Vec<String> {
    let header = format!("by tag ({})", rollup.namespace);
    if rollup.rows.is_empty() {
        return vec![format!("{header}: no test has a tag in it")];
    }
    let width = rollup.rows.iter().map(|row| named(row).chars().count()).max().unwrap_or_default();
    let line = |row: &TagRow| {
        let (tests, instances) = (plural(row.tests, "test"), plural(row.instances(), "instance"));
        format!("  {:<width$}  {tests} · {instances} · {}", named(row), row.totals.summary())
    };
    std::iter::once(header).chain(rollup.rows.iter().map(line)).collect()
}

/// The tag, then its title when a known namespace lists it.
fn named(row: &TagRow) -> String {
    row.title.as_ref().map_or_else(|| row.tag.clone(), |title| format!("{} {title}", row.tag))
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 { format!("1 {word}") } else { format!("{count} {word}s") }
}

#[cfg(test)]
mod tests {
    use vc_engine::{TagRollup, TagRow, Totals};

    use super::lines;

    #[test]
    fn a_rollup_lists_each_tag_with_its_title_tests_and_counts() {
        let totals = Totals { passed: 15, failed: 1, ..Totals::default() };
        let title = Some("Prompt Injection".to_owned());
        let rows = vec![
            TagRow { tag: "owasp-llm01".to_owned(), title, tests: 2, totals },
            TagRow {
                tag: "owasp-llm99".to_owned(),
                title: None,
                tests: 1,
                totals: Totals { skipped: 1, ..Totals::default() },
            },
        ];
        let rollup = TagRollup { namespace: "owasp".to_owned(), rows };
        assert_eq!(
            lines(&rollup),
            [
                "by tag (owasp)",
                "  owasp-llm01 Prompt Injection  2 tests · 16 instances · 15 passed · 1 failed",
                "  owasp-llm99                   1 test · 1 instance · 0 passed · 1 skipped",
            ]
        );
        let empty = TagRollup { namespace: "atlas".to_owned(), rows: Vec::new() };
        assert_eq!(lines(&empty), ["by tag (atlas): no test has a tag in it"]);
    }
}
