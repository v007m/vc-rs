//! `vc check`'s findings on what the config selects by name (D975): a schedule's `selectors` and
//! an alert's `tags`. Each selector word goes through the planner's selection on its own. An ID
//! that names nothing is V2003; a tag, grep or glob that selects no test is V4021. The compiler
//! may not import the planner, so these run in the engine, once the program is built.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{Program, SourceFileId, SourceFiles};
use vc_parser::Node;
use vc_planner::{PlanError, PlanOptions, Selection};

use crate::config_tree::ConfigTree;

/// The findings on every word of the config's `schedules[].selectors` and `alerts[].tags`.
pub fn diagnostics(config: &ConfigTree<'_>, program: &Program) -> Vec<Diagnostic> {
    if program.tests.is_empty() {
        return Vec::new();
    }
    let Some(root) = config.root() else { return Vec::new() };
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
    let refusal = refusal(program, &selection(text, &program.files))?;
    match refusal {
        PlanError::UnknownSelector { .. } if !is_glob(text) => {
            let found = Diagnostic::new(Code::V2003, word.span, refusal.to_string()).label("no such test or file");
            Some(refusal.help().into_iter().fold(found, Diagnostic::help))
        }
        PlanError::UnknownSelector { .. } => Some(unmatched(word, &refusal.to_string(), None)),
        PlanError::NothingSelected { reason, suggestion } => Some(unmatched(word, &reason, suggestion.as_deref())),
        _ => None,
    }
}

/// The finding on the alert tag `tag`, when no test has it; a fix to the closest tag when the
/// tag is written plainly, certain when only the case differs (D952, D1632), and never one that
/// writes the tag back as it is (D1644).
fn tag_finding(program: &Program, tag: &Node) -> Option<Diagnostic> {
    let written = tag.as_str()?;
    let selection = Selection { tags: vec![written.to_owned()], ..Selection::default() };
    let PlanError::NothingSelected { reason, suggestion } = refusal(program, &selection)? else { return None };
    let suggestion = suggestion.filter(|near| near != written);
    let found = unmatched(tag, &reason, suggestion.as_deref());
    match suggestion {
        Some(near) if tag.span.byte_range().len() == written.len() => {
            let edit = vec![TextEdit::replace(tag.span, near.as_str())];
            let title = format!("Write `{near}`");
            let fix = if near.eq_ignore_ascii_case(written) {
                Fix::certain(title, edit)
            } else {
                Fix::suggested(title, edit)
            };
            Some(found.fix(fix))
        }
        _ => Some(found),
    }
}

/// V4021 on `node`, with the tag closest to it when there is one.
fn unmatched(node: &Node, reason: &str, near: Option<&str>) -> Diagnostic {
    let found = Diagnostic::new(Code::V4021, node.span, reason).label("matches no test");
    match near {
        Some(near) => found.help(format!("did you mean the tag `{near}`?")),
        None => found.help(
            "write a tag, ID or pattern that a test has, or remove it; `vc list tests` lists the tests and their tags",
        ),
    }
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
/// `--tag smoke`, `--tag=smoke`, `-g text`, `--grep text`, an ID, a glob or a path of `files`.
fn selection(word: &str, files: &SourceFiles) -> Selection {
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
        } else if names_path(files, token) {
            selection.paths.push(token.to_owned());
        } else {
            selection.ids.push(token.to_owned());
        }
    }
    selection
}

/// Whether `word` names a file or folder of the project, so it selects as a path, as `vc run`
/// takes a selector that is there on disk (D1011). The project's files, which discovery found,
/// stand in for the disk, so `vc ui`, `vc check` and `vc run` read a word the same way.
pub fn names_path(files: &SourceFiles, word: &str) -> bool {
    let wanted = word.trim_start_matches("./").trim_end_matches('/');
    let ids = (0..files.len()).filter_map(|index| u32::try_from(index).ok().map(SourceFileId::new));
    ids.filter_map(|id| files.get(id)).any(|file| {
        let path = file.path.as_str();
        !wanted.is_empty() && (path == wanted || path.strip_prefix(wanted).is_some_and(|rest| rest.starts_with('/')))
    })
}

#[cfg(test)]
mod tests {
    use vc_model::{ContentHash, SourceFile, SourceFiles, SourcePath};

    use super::{names_path, selection};

    /// A project of one test file, `services/users/crud.test.yaml`.
    fn files() -> SourceFiles {
        let path = SourcePath::new("services/users/crud.test.yaml").unwrap();
        let mut files = SourceFiles::new();
        files.push(SourceFile { path, text: String::new(), hash: ContentHash::new([0; 32]) }).unwrap();
        files
    }

    #[test]
    fn a_word_is_a_path_when_it_names_a_file_or_folder_of_the_project() {
        let files = files();
        for word in ["services", "services/users/", "./services/users", "services/users/crud.test.yaml"] {
            assert!(names_path(&files, word), "{word}");
        }
        for word in ["serv", "services/user", "users.crud", "orders/", "", "./"] {
            assert!(!names_path(&files, word), "{word}");
        }
        assert_eq!(selection("services", &files).paths, ["services"]);
        assert_eq!(selection("orders/", &files).ids, ["orders/"]);
    }

    #[test]
    fn a_word_is_read_as_vc_run_reads_its_flags() {
        let files = files();
        let selection = |word: &str| selection(word, &files);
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
