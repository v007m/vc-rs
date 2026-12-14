//! `command:` on Windows (D181, D1149): `args` runs its program with no shell, and a value `cmd`
//! would act on in a `run` line is V5111.
#![cfg(windows)]

use crate::{CONFIG, Project};

fn steps(lines: &str) -> (&'static str, String) {
    ("services/tools/shell.test.yaml", format!("tests:\n  - id: runsShell\n    steps:\n{lines}"))
}

#[test]
fn args_run_with_no_shell() {
    let (path, test) = steps("      - command: {args: [cmd, /C, echo ok]}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
}

#[test]
fn a_value_cmd_would_act_on_in_a_run_line_is_v5111() {
    let (path, test) = steps("      - command: {run: 'echo ${var.word}'}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run", "--set", "vars.word=a&b"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5111"), "{said}");
}
