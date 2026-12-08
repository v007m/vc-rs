//! `vc check`'s findings on what the config selects by name (D975): a schedule's `selectors` and
//! an alert's `tags`. Each selector word goes through the planner's selection on its own. An ID
//! that names nothing is V2003; a tag, grep or glob that selects no test is V4021. The compiler
//! may not import the planner, so these run in the engine, once the program is built.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Program, SourceFiles};
use vc_parser::{Node, Syntax};
use vc_planner::{PlanError, PlanOptions, Selection};

use crate::check_alerts::config;

/// The findings on every word of the config's `schedules[].selectors` and `alerts[].tags`.
pub fn diagnostics(files: &SourceFiles, program: &Program) -> Vec<Diagnostic> {
    if program.tests.is_empty() {
        return Vec::new();
    }
    let Some((id, file)) = config(files) else { return Vec::new() };
    let (root, _) = vc_parser::parse(id, Syntax::of(&file.path), &file.text);
    let Some(root) = root else { return Vec::new() };
    let lists = |list: &str, key: &str| -> Vec<Node> {
        let items = root.get(list).map(Node::items).unwrap_or_default();
        items.iter().flat_map(|item| words(item, key)).cloned().collect()
    };
    let selectors = lists("schedules", "selectors").into_iter().filter_map(|word| word_finding(program, &word));
    let tags = lists("alerts", "tags").into_iter().filter_map(|tag| tag_finding(program, &tag));
    selectors.chain(tags).collect()
}

/// The words under `key` of `item`: its one text, or the items of its list.
fn words<'n>(item: &'n Node, key: &str) -> Vec<&'n Node> {
    match item.get(key) {
        Some(value) if value.as_scalar().is_some() => vec![value],
        Some(value) => value.items().iter().collect(),
        None => Vec::new(),
    }
}

/// The finding on the selector `word`, when it selects nothing.
fn word_finding(program: &Program, word: &Node) -> Option<Diagnostic> {
    let text = word.as_str()?;
    let refusal = refusal(program, &selection(text))?;
    match refusal {
        PlanError::UnknownSelector { .. } if !is_glob(text) => {
            let found = Diagnostic::new(Code::V2003, word.span, refusal.to_string()).label("no such test or file");
            Some(refusal.help().into_iter().fold(found, Diagnostic::help))
        }
        PlanError::UnknownSelector { .. } => Some(unmatched(word, &refusal.to_string())),
        PlanError::NothingSelected { reason } => Some(unmatched(word, &reason)),
        _ => None,
    }
}

/// The finding on the alert tag `tag`, when no test has it.
fn tag_finding(program: &Program, tag: &Node) -> Option<Diagnostic> {
    let selection = Selection { tags: vec![tag.as_str()?.to_owned()], ..Selection::default() };
    match refusal(program, &selection)? {
        PlanError::NothingSelected { reason } => Some(unmatched(tag, &reason)),
        _ => None,
    }
}

fn unmatched(node: &Node, reason: &str) -> Diagnostic {
    Diagnostic::new(Code::V4021, node.span, reason).label("matches no test").help(
        "write a tag, ID or pattern that a test has, or remove it; `vc list tests` lists the tests and their tags",
    )
}

/// Why the planner refuses `selection` over `program`; `None` when it selects a test.
fn refusal(program: &Program, selection: &Selection) -> Option<PlanError> {
    vc_planner::plan(program, selection, &PlanOptions::default()).err()
}

/// Whether the word is a pattern over IDs.
fn is_glob(word: &str) -> bool {
    word.contains(['*', '?', '['])
}

/// The flags that take a tag expression, and those that take text.
const TAG_FLAGS: [&str; 2] = ["-t", "--tag"];
const GREP_FLAGS: [&str; 2] = ["-g", "--grep"];

/// The selection a word of `selectors` stands for, written as `vc run` takes it: `-t smoke`,
/// `--tag smoke`, `--tag=smoke`, `-g text`, `--grep text`, an ID, a glob or a path.
fn selection(word: &str) -> Selection {
    let mut selection = Selection::default();
    let mut tokens = word.split_whitespace();
    while let Some(token) = tokens.next() {
        if TAG_FLAGS.contains(&token) {
            selection.tags.extend(tokens.next().map(str::to_owned));
        } else if GREP_FLAGS.contains(&token) {
            selection.grep = tokens.next().map(str::to_owned);
        } else if let Some(tag) = token.strip_prefix("--tag=") {
            selection.tags.push(tag.to_owned());
        } else if let Some(text) = token.strip_prefix("--grep=") {
            selection.grep = Some(text.to_owned());
        } else if token == "--include-skipped" {
            selection.include_skipped = true;
        } else if token.contains('/') {
            selection.paths.push(token.to_owned());
        } else {
            selection.ids.push(token.to_owned());
        }
    }
    selection
}

#[cfg(test)]
mod tests {
    use super::selection;

    #[test]
    fn a_word_is_read_as_vc_run_reads_its_flags() {
        let tagged = selection("-t smoke");
        assert_eq!((tagged.tags, tagged.ids), (vec!["smoke".to_owned()], Vec::<String>::new()));
        assert_eq!(selection("--tag=a,b").tags, ["a,b"]);
        assert_eq!(selection("--grep users").grep.as_deref(), Some("users"));
        assert_eq!(selection("users.crud#getsUser").ids, ["users.crud#getsUser"]);
        assert_eq!(selection("services/users/").paths, ["services/users/"]);
    }
}

#[cfg(test)]
#[path = "check_schedules_tests.rs"]
mod config_tests;
