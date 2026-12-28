//! The login-shell probe (D1827): `vc-desktop --vc-login-shell` leads a session of its own, so
//! the shell it becomes has no controlling terminal and is never stopped for reading one, and
//! it runs `$SHELL -i -l -c` with the script that prints the variables.
#![cfg(unix)]

use std::io::{self, Read as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// A shell that touches the terminal as an interactive one does, then says whether it leads its
/// own session and what it was asked to run.
const FAKE_SHELL: &str = r#"#!/bin/sh
{ read -r line < /dev/tty; } 2>/dev/null
leader=$(python3 -c 'import os, sys; print(os.getsid(0) == int(sys.argv[1]))' $$)
printf 'leader=%s args=%s' "$leader" "$*"
"#;

/// Writes the fake shell into `dir`; its path.
fn fake_shell(dir: &Path) -> io::Result<PathBuf> {
    let shell = dir.join("shell");
    std::fs::write(&shell, FAKE_SHELL)?;
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755))?;
    Ok(shell)
}

#[test]
fn the_probe_leads_its_own_session_and_becomes_the_login_shell_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let shell = fake_shell(dir.path()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_vc-desktop"))
        .arg("--vc-login-shell")
        .env("SHELL", &shell)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (sender, read) = mpsc::channel();
    std::thread::spawn(move || {
        let mut said = String::new();
        drop(sender.send(stdout.read_to_string(&mut said).map(|_| said)));
    });
    // A shell stopped for the terminal would never end; the first start of a new binary can be
    // slow on macOS, so the limit is generous.
    let said = read.recv_timeout(Duration::from_secs(30));
    if said.is_err() {
        drop(child.kill());
    }
    let said = said.expect("the probe ended").unwrap();
    assert!(child.wait().unwrap().success());
    let (leader, args) = said.split_once(" args=").unwrap();
    assert_eq!(leader, "leader=True", "{said}");
    assert!(args.starts_with("-i -l -c printf '%s' __vc_desktop_env__; env -0;"), "{args}");
}
