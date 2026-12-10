//! `vc build [--portable]` (D335, D1079–D1081): hands off to the project's own SDK, which loads
//! the code tests and writes their YAML to `.vibranium/build/<ts|py>/`. Node runs
//! `node <bin> build`, Python `<python> -m vibranium build`, both from the project root with no
//! shell, this `vc` as `VIBRANIUM_BIN`, and no `--profile`, `--set` or `--root`.

use std::path::{Path, PathBuf};
use std::process::Command;

use clap::Args;

use crate::build_detect::{self, NODE_SDK};
use crate::{Outcome, outcome, project};

/// The exit code of an interrupted build, which stops the next one.
const CANCELLED: u8 = 130;

/// `vc build`.
#[derive(Args)]
pub struct BuildArgs {
    /// Exits 1 when a test has an inline callback, which only the test runner can run.
    #[arg(long)]
    portable: bool,
}

/// An SDK's build, ready to start.
struct Build {
    /// `Node` or `Python`, for messages.
    sdk: &'static str,
    program: PathBuf,
    args: Vec<String>,
}

/// The builds ready to start, and why each listed SDK that cannot start cannot.
type Planned = (Vec<Build>, Vec<Outcome>);

/// `vc build`: the SDK build's exit code (0, 1, 2 or 130; any other is 70), the worst when both
/// SDKs build; 2 with V5122 when the project lists neither. An SDK that cannot start counts as 2
/// and does not stop the other's build.
pub fn run(args: &BuildArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let root = located.engine.root().to_path_buf();
    let (builds, refused) = match builds(&root, args.portable) {
        Ok(planned) => planned,
        Err(outcome) => return Ok(outcome),
    };
    let mut worst = 0;
    for refusal in refused {
        _ = outcome::finish(Ok(refusal));
        worst = worse(worst, 2);
    }
    let vc = std::env::current_exe()?;
    for build in &builds {
        let code = start(build, &root, &vc);
        if code == CANCELLED {
            return Ok(Outcome::Exit(CANCELLED));
        }
        worst = worse(worst, code);
    }
    Ok(Outcome::Exit(worst))
}

/// The builds of the SDKs the project lists, Node first, then Python, and why each listed SDK
/// that cannot build cannot.
fn builds(root: &Path, portable: bool) -> Result<Planned, Outcome> {
    let (mut builds, mut refused) = (Vec::new(), Vec::new());
    let mut tail = vec!["build".to_owned()];
    tail.extend(portable.then(|| "--portable".to_owned()));
    if build_detect::lists_node(root) {
        match build_detect::node_script(root) {
            Ok(script) => {
                let args = std::iter::once(script.to_string_lossy().into_owned()).chain(tail.clone()).collect();
                builds.push(Build { sdk: "Node", program: PathBuf::from("node"), args });
            }
            Err(reason) => refused.push(node_refused(&reason)),
        }
    }
    if build_detect::lists_python(root) {
        match build_detect::python(root) {
            Some(python) => {
                let args = ["-m", "vibranium"].map(str::to_owned).into_iter().chain(tail).collect();
                builds.push(Build { sdk: "Python", program: python, args });
            }
            None => refused.push(no_python()),
        }
    }
    if builds.is_empty() && refused.is_empty() {
        return Err(Outcome::Helped(
            "V5122: no Vibranium SDK in this project, so there is nothing to build".to_owned(),
            Some(format!(
                "add one: `npm install --save-dev {NODE_SDK}`, or `pip install vibranium` with `vibranium` in pyproject.toml or requirements.txt"
            )),
        ));
    }
    Ok((builds, refused))
}

fn node_refused(reason: &str) -> Outcome {
    Outcome::Helped(
        format!("cannot start the Node SDK's build: {reason}"),
        Some("install the project's packages (`npm install`), then run `vc build` again".to_owned()),
    )
}

fn no_python() -> Outcome {
    Outcome::Helped(
        "cannot find the project's Python".to_owned(),
        Some("set VIBRANIUM_PYTHON, activate the virtual environment, or put python3 on PATH".to_owned()),
    )
}

/// Runs `build` and gives its exit code: 0, 1, 2 and 130 as they are, any other as 70 with a hint.
fn start(build: &Build, root: &Path, vc: &Path) -> u8 {
    let mut command = Command::new(&build.program);
    command.args(&build.args).current_dir(root).env("VIBRANIUM_BIN", vc);
    let status = match command.status() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("error: cannot start the {} SDK's build ({}): {error}", build.sdk, build.program.display());
            return 70;
        }
    };
    match status.code().and_then(|code| u8::try_from(code).ok()) {
        Some(code @ (0 | 1 | 2 | CANCELLED)) => code,
        other => {
            let code = other.map_or_else(|| "no exit code".to_owned(), |code| format!("exit code {code}"));
            eprintln!("error: the {} SDK's build ended with {code}", build.sdk);
            eprintln!(
                "  = help: run the build directly to see why: {} {}",
                build.program.display(),
                build.args.join(" ")
            );
            70
        }
    }
}

/// The worse of two exit codes: 70, then 2, then 1, then 0.
fn worse(a: u8, b: u8) -> u8 {
    let rank = |code: u8| [0, 1, 2, 70].iter().position(|&known| known == code).unwrap_or(3);
    if rank(b) > rank(a) { b } else { a }
}

#[cfg(test)]
mod tests {
    use super::worse;

    #[test]
    fn the_worst_code_wins() {
        assert_eq!([0, 1, 2, 70].map(|code| worse(code, 1)), [1, 1, 2, 70]);
        assert_eq!(worse(2, 70), 70);
    }
}
