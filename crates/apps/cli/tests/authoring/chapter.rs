//! A tutorial chapter under test: its code blocks are the files a test writes, and the lines it
//! shows after each `$ <command>` are what the command must print (timings and report paths
//! aside).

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

/// `line` with its words single-spaced and each `<n>ms` read as `Nms`.
fn normal(line: &str) -> String {
    let words = line.split_whitespace().map(|word| if is_millis(word) { "Nms" } else { word });
    words.collect::<Vec<_>>().join(" ")
}

fn is_millis(word: &str) -> bool {
    word.strip_suffix("ms").is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}
