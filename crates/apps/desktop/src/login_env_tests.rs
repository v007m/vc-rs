use std::process::Command;
use std::time::{Duration, Instant};

use super::{MARK, output, parsed};

fn between(entries: &str) -> String {
    format!("Last login: today\nwelcome{MARK}{entries}{MARK}")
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
