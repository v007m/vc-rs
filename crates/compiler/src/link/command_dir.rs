//! A `command:` step's `dir` written as plain text (V2212, D1149): a folder inside the project.
//! A command runs where a cloned project says, so an absolute path or a `..` that climbs above
//! the root would run it anywhere on the machine. A `dir` with a `${…}` is checked when it is
//! rendered (V5140), and the run follows links there too.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_parser::Node;

use super::project;
use super::project::Project;

/// Checks the `dir` of every `command:` step.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    for source in &project.sources {
        for node in project::actions(source) {
            let dir = node.get("command").and_then(|command| command.get("dir"));
            diagnostics.extend(dir.and_then(leaving));
        }
    }
    diagnostics
}

/// V2212 when `node`, a literal `dir`, leaves the project.
fn leaving(node: &Node) -> Option<Diagnostic> {
    let written = node.as_str().filter(|written| !written.contains("${"))?;
    if !vc_model::escapes(written) {
        return None;
    }
    let message = format!("`dir` is `{written}`, which leaves the project");
    Some(
        Diagnostic::new(Code::V2212, node.span, message)
            .label("an absolute path, or a `..` above the project root")
            .help("a command runs inside the project: write a folder relative to its root, such as `services/app`"),
    )
}

#[cfg(test)]
mod tests {
    use vc_diagnostics::Code;

    use crate::testing::feed;

    const APIS: &str = "baseUrl: ${var.apiUrl}\napis:\n  - id: get\n    path: /users/1\n";

    fn codes(dir: &str) -> Vec<Code> {
        let tests = format!("tests:\n  - id: runsIt\n    steps:\n      - command: {{run: ls, dir: '{dir}'}}\n");
        feed(APIS, &tests).diagnostics.iter().map(|found| found.code).collect()
    }

    #[test]
    fn a_folder_inside_the_project_passes() {
        for dir in ["services/app", "./sub", "a/../b", "${var.apiUrl}/../.."] {
            assert_eq!(codes(dir), [], "{dir}");
        }
    }

    #[test]
    fn an_absolute_path_or_a_climb_above_the_root_is_v2212() {
        for dir in ["../out", "/tmp", "C:\\out", "a/../../b"] {
            assert_eq!(codes(dir), [Code::V2212], "{dir}");
        }
    }

    #[test]
    fn it_is_checked_in_a_lifecycle_block_and_a_test_before_too() {
        let tests = "beforeAll:\n  - command: {run: ls, dir: ../x}\ntests:\n  - id: runsIt\n    before:\n      - command: {run: ls, dir: /tmp}\n    call: feed#get\n";
        let found: Vec<Code> = feed(APIS, tests).diagnostics.iter().map(|found| found.code).collect();
        assert_eq!(found, [Code::V2212, Code::V2212]);
    }
}
