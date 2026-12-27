//! A tutorial chapter under test: its code blocks are the files a test writes, and the lines it
//! shows after each `$ <command>` are what the command must print (durations, in any form, and
//! report paths aside).

use std::process::Output;

use crate::said;

/// A chapter's text.
#[derive(Clone, Copy)]
pub struct Chapter(pub &'static str);

impl Chapter {
    /// The body of the code block titled `title`, its list indent taken off.
    pub fn block(self, title: &str) -> String {
        let open = format!("title=\"{title}\"");
        let start = self.0.find(&open).unwrap_or_else(|| panic!("no block {title}"));
        let body = &self.0[start..];
        let body = &body[body.find('\n').unwrap_or(0) + 1..];
        let lines: Vec<&str> = body.lines().take_while(|line| line.trim() != "```").collect();
        let unindented: Vec<&str> = lines.iter().map(|line| line.strip_prefix("   ").unwrap_or(line)).collect();
        unindented.join("\n") + "\n"
    }

    /// The lines the chapter shows after `$ <command>`, up to the next command or the block's end.
    pub fn shown(self, command: &str, nth: usize) -> Vec<String> {
        let prompt = format!("$ {command}\n");
        let at = self.0.match_indices(&prompt).nth(nth).unwrap_or_else(|| panic!("no `{command}` #{nth}")).0;
        let after = &self.0[at + prompt.len()..];
        let lines = after.lines().map(str::trim).take_while(|line| *line != "```" && !line.starts_with("$ "));
        lines.filter(|line| !line.is_empty() && !line.starts_with("reports ")).map(normal).collect()
    }

    /// Asserts that every line the chapter shows for `$ <command>` (the `nth` time) is in
    /// `output`; a `vc plugin add` shown again may show nothing.
    pub fn matches(self, output: &Output, (command, nth): (&str, usize)) {
        let printed: Vec<String> = said(output).lines().map(normal).collect();
        let lines = self.shown(command, nth);
        assert!(
            !lines.is_empty() || command.starts_with("vc plugin add") && nth > 0,
            "`{command}` #{nth} shows nothing"
        );
        for line in lines {
            assert!(printed.contains(&line), "`{command}` printed no `{line}`:\n{}", said(output));
        }
    }
}

/// `line` with its words single-spaced and each duration, in any form vc prints one (`47ms`,
/// `1.0s`, `2m 5s`), read as `<t>`: a slow runner takes longer than the chapter shows.
fn normal(line: &str) -> String {
    let mut words = line.split_whitespace().peekable();
    let mut out = Vec::new();
    while let Some(word) = words.next() {
        let minutes = count(word, "m") && words.peek().is_some_and(|next| count(next, "s"));
        if minutes {
            words.next();
        }
        out.push(if minutes || is_duration(word) { "<t>" } else { word });
    }
    out.join(" ")
}

/// Whether `word` is a duration under a minute as vc prints it: `47ms` or `1.0s`.
fn is_duration(word: &str) -> bool {
    let seconds = word.strip_suffix('s').and_then(|seconds| seconds.split_once('.'));
    count(word, "ms") || seconds.is_some_and(|(whole, tenth)| digits(whole) && tenth.len() == 1 && digits(tenth))
}

/// Whether `word` is digits then `unit`.
fn count(word: &str, unit: &str) -> bool {
    word.strip_suffix(unit).is_some_and(digits)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

#[test]
fn a_duration_in_any_form_vc_prints_reads_the_same() {
    let shown = "2 passed   48ms · profile dev";
    for printed in ["2 passed 48ms · profile dev", "2 passed  1.0s · profile dev", "2 passed 2m 5s · profile dev"] {
        assert_eq!(normal(printed), normal(shown), "{printed}");
    }
    assert_eq!(normal(shown), "2 passed <t> · profile dev");
    for kept in ["5m", "1.25s", "ms", "1.s", "a1ms", "2m x", "v1.0s"] {
        assert_eq!(normal(kept), kept, "{kept} is no duration");
    }
}
