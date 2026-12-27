//! `vc secrets … --scratchpad` (D1704): the Scratch Pad's secrets by name; without
//! `--scratchpad` it refuses, since a project's secrets live in its own provider.

use crate::{CONFIG, Project, said};

#[test]
fn without_scratchpad_it_refuses_with_exit_2() {
    let project = Project::new(&[CONFIG]);
    let output = project.vc(&["secrets", "list"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("vc secrets works on the Scratch Pad only") && stderr.contains("--scratchpad"), "{stderr}");
}

#[test]
fn an_empty_scratchpad_lists_no_secrets_and_a_blank_value_is_refused() {
    let project = Project::new(&[]);
    let listed = project.vc(&["secrets", "list", "--scratchpad"]).output().unwrap();
    assert_eq!(listed.status.code(), Some(0), "{}", said(&listed));
    assert_eq!(String::from_utf8_lossy(&listed.stdout), format!("no Scratch Pad secrets\n{}", lifetime_note()));
    let blank = project.vc(&["secrets", "set", "TOKEN", "--scratchpad"]).output().unwrap();
    assert_eq!(blank.status.code(), Some(2), "{}", said(&blank));
    assert!(String::from_utf8_lossy(&blank.stderr).contains("cannot be blank"), "{}", said(&blank));
}

/// The line `list` and `set` end with where the keychain forgets values on its own (D1755).
fn lifetime_note() -> &'static str {
    if cfg!(target_os = "linux") {
        "note: on Linux the kernel keyring keeps a value for the login session only: after a restart, store it again\n"
    } else {
        ""
    }
}
