//! `vc build [--portable]` (D335, D1079–D1081, D1901): hands off to the project's own SDK, which
//! loads the code tests and writes their YAML to `.vibranium/build/<ts|py|go>/`. Node runs
//! `node <bin> build`, Python `<python> -m vibranium build`, Go `go run …/cmd/vibranium-build
//! build`, each from the project root with no shell, this `vc` as `VIBRANIUM_BIN`, and no
//! `--profile`, `--set` or `--root`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use clap::Args;

use crate::build_detect::{self, NODE_SDK};
use crate::go_detect;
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
    /// `Node`, `Python` or `Go`, for messages.
    sdk: &'static str,
    program: PathBuf,
    args: Vec<String>,
    /// The stdout line that gives the build's own exit code, for a build whose launcher hides it:
    /// `go run` exits 1 whatever code its program ends with.
    reported: Option<&'static str>,
}

/// The line the Go build's entry ends its stdout with, then its exit code.
const GO_EXIT: &str = "vibranium-build: exit ";

/// The builds ready to start, and why each listed SDK that cannot start cannot.
type Planned = (Vec<Build>, Vec<Outcome>);

/// `vc build`: the SDK build's exit code (0, 1, 2 or 130; any other is 70), the worst when more
/// than one SDK builds; 2 with V5122 when the project lists none, and 0 for a listed SDK with
/// nothing to build. An SDK that cannot start counts as 2 and does not stop the other's build.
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

/// An SDK's build from the root and its `build [--portable]` arguments, none when the SDK has
/// nothing to build, or why it cannot start.
type Plan = fn(&Path, Vec<String>) -> Result<Option<Build>, Outcome>;

/// How `vc build` starts one SDK's build: a registry entry.
struct SdkBuild {
    /// Whether the project lists the SDK.
    lists: fn(&Path) -> bool,
    plan: Plan,
}

/// Every SDK `vc build` hands off to, in the order they build.
const SDK_BUILDS: [SdkBuild; 3] = [
    SdkBuild { lists: build_detect::lists_node, plan: node_build },
    SdkBuild { lists: build_detect::lists_python, plan: python_build },
    SdkBuild { lists: go_detect::lists_go_module, plan: go_build },
];

/// The builds of the SDKs the project lists, Node first, then Python, then Go, and why each
/// listed SDK that cannot build cannot.
fn builds(root: &Path, portable: bool) -> Result<Planned, Outcome> {
    let (mut builds, mut refused) = (Vec::new(), Vec::new());
    let mut tail = vec!["build".to_owned()];
    tail.extend(portable.then(|| "--portable".to_owned()));
    let mut listed = false;
    for sdk in SDK_BUILDS.iter().filter(|sdk| (sdk.lists)(root)) {
        listed = true;
        match (sdk.plan)(root, tail.clone()) {
            Ok(build) => builds.extend(build),
            Err(refusal) => refused.push(refusal),
        }
    }
    if !listed {
        return Err(Outcome::Helped(
            "V5122: no Vibranium SDK in this project, so there is nothing to build".to_owned(),
            Some(format!(
                "add one: `npm install --save-dev {NODE_SDK}`, `pip install vibranium` with `vibranium` in pyproject.toml or requirements.txt, or `go get github.com/v007m/vc-rs/sdks/go`"
            )),
        ));
    }
    Ok((builds, refused))
}

/// `node <the installed SDK's bin> build`.
fn node_build(root: &Path, tail: Vec<String>) -> Result<Option<Build>, Outcome> {
    let script = build_detect::node_script(root).map_err(|reason| node_refused(&reason))?;
    let args = std::iter::once(script.to_string_lossy().into_owned()).chain(tail).collect();
    Ok(Some(Build { sdk: "Node", program: PathBuf::from("node"), args, reported: None }))
}

/// `<python> -m vibranium build`.
fn python_build(root: &Path, tail: Vec<String>) -> Result<Option<Build>, Outcome> {
    let python = build_detect::python(root).ok_or_else(no_python)?;
    let args = ["-m", "vibranium"].map(str::to_owned).into_iter().chain(tail).collect();
    Ok(Some(Build { sdk: "Python", program: python, args, reported: None }))
}

/// `go run github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build build`, at the version the
/// project's `go.mod` requires. In a vendored module that does not list it as a tool it is
/// refused, or, when no test names a `TestVibranium` function, left out with nothing to build.
fn go_build(root: &Path, tail: Vec<String>) -> Result<Option<Build>, Outcome> {
    if go_detect::go_vendored_without_build(root) {
        if !go_detect::has_go_entries(root) {
            eprintln!("the Go SDK has nothing to build: no test under the root names a TestVibranium function");
            return Ok(None);
        }
        return Err(Outcome::Helped(
            "cannot start the Go SDK's build: the module is vendored, and vendor/ has no vibranium-build".to_owned(),
            Some(format!("add it as a tool, `go get -tool {}`, then `go mod vendor`", go_detect::GO_BUILD)),
        ));
    }
    let args = ["run", go_detect::GO_BUILD].map(str::to_owned).into_iter().chain(tail).collect();
    Ok(Some(Build { sdk: "Go", program: PathBuf::from("go"), args, reported: Some(GO_EXIT) }))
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
    let ran = match build.reported {
        Some(prefix) => reported(&mut command, prefix),
        None => command.status().map(|status| (status.code(), true)),
    };
    let (code, said) = match ran {
        Ok(ran) => ran,
        Err(error) => {
            eprintln!("error: cannot start the {} SDK's build ({}): {error}", build.sdk, build.program.display());
            return 70;
        }
    };
    if !said {
        eprintln!("error: the {} SDK's build did not start; the output above says why", build.sdk);
        return 2;
    }
    match code.and_then(|code| u8::try_from(code).ok()) {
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

/// Runs `command` with its stdout read, printing each line but the one that starts with
/// `prefix`, and gives the code that line names, or the launcher's own when it succeeded; false
/// when the build failed without naming one, so it never started.
fn reported(command: &mut Command, prefix: &str) -> std::io::Result<(Option<i32>, bool)> {
    let output = command.stdout(Stdio::piped()).stderr(Stdio::inherit()).output()?;
    let mut code = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        match line.strip_prefix(prefix).and_then(|rest| rest.trim().parse().ok()) {
            Some(named) => code = Some(named),
            None => println!("{line}"),
        }
    }
    Ok(match code {
        Some(code) => (Some(code), true),
        None => (output.status.code(), output.status.success()),
    })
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
