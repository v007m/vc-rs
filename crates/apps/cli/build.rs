//! The build facts `vc --version` prints (D1020): the commit and its date, read from git when the
//! source is a checkout, and the target triple. A build without git (a source tarball, the
//! image's source build) says `unknown` instead of failing. The names are `VIBRANIUM_BUILD_*`,
//! not `VC_*`: Cargo also sets them for the processes `cargo run` and `cargo test` start, and vc
//! warns about a `VC_` name it does not read (V4020).

use std::env;
use std::path::Path;
use std::process::Command;

const UNKNOWN: &str = "unknown";

fn main() {
    let commit = git(&["rev-parse", "--short=9", "HEAD"]);
    let date = git(&["log", "-1", "--format=%cs", "HEAD"]);
    let target = env::var("TARGET").unwrap_or_else(|_| UNKNOWN.to_owned());
    println!("cargo:rustc-env=VIBRANIUM_BUILD_COMMIT={}", commit.as_deref().unwrap_or(UNKNOWN));
    println!("cargo:rustc-env=VIBRANIUM_BUILD_DATE={}", date.as_deref().unwrap_or(UNKNOWN));
    println!("cargo:rustc-env=VIBRANIUM_BUILD_TARGET={target}");
    println!("cargo:rerun-if-changed=build.rs");
    for name in ["HEAD", "logs/HEAD"] {
        watch_git_path(name);
    }
}

/// Reruns this script when the git file `name` changes: `HEAD` on a checkout, `logs/HEAD` on
/// every commit. A file that does not exist is not watched, so a build without git is not redone
/// each time.
fn watch_git_path(name: &str) {
    let Some(path) = git(&["rev-parse", "--git-path", name]) else { return };
    if Path::new(&path).exists() {
        println!("cargo:rerun-if-changed={path}");
    }
}

/// The trimmed output of `git <args>`, or `None` when git is missing, fails or prints nothing.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (output.status.success() && !text.is_empty() && !text.contains('\n')).then(|| text.to_owned())
}
