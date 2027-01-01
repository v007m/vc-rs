//! `command:` on Windows (D181, D1149): `args` runs its program with no shell, a value `cmd`
//! would act on in a `run` line is V5111, and a background program's tree is gone after the run.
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

/// A background PowerShell that writes its pid, says `up` once `ready_after` seconds pass, and
/// would then sleep for 30 s.
fn powershell(ready_after: u32, background: &str) -> (&'static str, String) {
    let script = format!("Set-Content pid.txt $PID; Start-Sleep {ready_after}; Write-Output up; Start-Sleep 30");
    steps(&format!(
        "      - command:\n          args: [powershell, -NoProfile, -Command, '{script}']\n          background: {background}\n"
    ))
}

/// Whether the process the background program wrote to `pid.txt` is still listed. With no
/// `pid.txt`, PowerShell was stopped before it got that far (a cold start on a slow runner), so it
/// is not alive.
fn alive(project: &Project) -> bool {
    let Ok(pid) = std::fs::read_to_string(project.path().join("pid.txt")) else {
        return false;
    };
    let pid = pid.trim().to_owned();
    let filter = format!("PID eq {pid}");
    let listed = std::process::Command::new("tasklist").args(["/FI", &filter, "/NH"]).output().unwrap();
    String::from_utf8_lossy(&listed.stdout).contains(&pid)
}

#[test]
fn a_background_program_is_stopped_by_the_test_s_cleanup() {
    let (path, test) = powershell(0, "{ready: {log: up}}");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let started = std::time::Instant::now();
    let output = project.vc(&["run"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    assert!(started.elapsed() < std::time::Duration::from_secs(25), "the stop waited for the program");
    assert!(!alive(&project), "the background program outlived the run");
}

#[test]
fn a_background_program_not_ready_in_time_is_v5104_and_is_stopped() {
    let (path, test) = powershell(30, "{ready: {log: up}, within: 10s}");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5104") && said.contains("not ready within 10s"), "{said}");
    assert!(!alive(&project), "the background program outlived the run");
}
