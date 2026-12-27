use std::process::Command;
use std::time::{Duration, Instant};

use super::{END, MARK, output, parsed};

fn between(entries: &str) -> String {
    format!("Last login: today\nwelcome{MARK}{entries}{END}")
}

#[test]
fn the_variables_between_the_marks_are_read_and_what_the_startup_files_print_is_skipped() {
    let vars = parsed(&between("PATH=/opt/bin:/usr/bin\0EDITOR=vi\0")).unwrap();
    assert_eq!(vars, [("PATH".to_owned(), "/opt/bin:/usr/bin".to_owned()), ("EDITOR".to_owned(), "vi".to_owned())]);
}

#[test]
fn a_value_keeps_its_equals_signs_and_newlines() {
    let vars = parsed(&between("OPTS=a=b\0MULTI=one\ntwo\0")).unwrap();
    assert_eq!(vars[0], ("OPTS".to_owned(), "a=b".to_owned()));
    assert_eq!(vars[1], ("MULTI".to_owned(), "one\ntwo".to_owned()));
}

#[test]
fn the_shells_own_bookkeeping_is_left_out() {
    let vars = parsed(&between("_=/usr/bin/env\0PWD=/\0OLDPWD=/tmp\0SHLVL=2\0HOME=/home/a\0")).unwrap();
    assert_eq!(vars, [("HOME".to_owned(), "/home/a".to_owned())]);
}

#[test]
fn output_with_no_marks_or_no_variables_gives_nothing() {
    assert_eq!(parsed("PATH=/usr/bin\0"), None);
    assert_eq!(parsed(&format!("{MARK}PATH=/usr/bin")), None);
    assert_eq!(parsed(&format!("{MARK}PATH=/usr/bin\0{MARK}")), None, "the end is its own mark");
    assert_eq!(parsed(&between("")), None);
    assert_eq!(parsed(&between("=nameless\0")), None);
}

#[cfg(unix)]
#[test]
fn a_shell_that_answers_in_time_is_read() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "printf 'ok'"]);
    assert_eq!(output(command, Duration::from_secs(10)).as_deref(), Some("ok"));
}

#[cfg(unix)]
#[test]
fn a_shell_that_outlasts_the_limit_is_killed_and_gives_nothing() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 30"]);
    let started = Instant::now();
    assert_eq!(output(command, Duration::from_millis(200)), None);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_program_that_cannot_start_gives_nothing() {
    let command = Command::new("/no/such/shell-for-vc-desktop");
    assert_eq!(output(command, Duration::from_secs(1)), None);
}

#[cfg(unix)]
#[test]
fn a_program_a_startup_file_leaves_holding_the_output_neither_holds_the_read_nor_outlives_it() {
    let dir = tempfile::tempdir().unwrap();
    let pid = dir.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; printf 'hi{MARK}PATH=/x\\0{END}'", pid.display());
    let mut command = Command::new("/bin/sh");
    command.args(["-c", &script]);
    let started = Instant::now();
    let read = output(command, Duration::from_secs(10)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(5), "not held up by the program left running");
    assert_eq!(parsed(&read).unwrap(), [("PATH".to_owned(), "/x".to_owned())]);
    let left = std::fs::read_to_string(&pid).unwrap();
    let alive = || Command::new("kill").args(["-0", left.trim()]).status().is_ok_and(|status| status.success());
    for _ in 0..50 {
        if !alive() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the program left running was not killed");
}
