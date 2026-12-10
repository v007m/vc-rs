//! `vc build` hands off to the SDK the project lists (D335, D1080): Node through the installed
//! package's `vibranium-sdk` bin, Python through `<python> -m vibranium`, each from the root with
//! `VIBRANIUM_BIN` set; 0, 1, 2 and 130 pass through, other codes are 70, and the worst wins.
//! Fake runtimes record how they were started.

use crate::{CONFIG, Project, said};

#[test]
fn a_project_with_no_sdk_is_v5122_and_exit_2() {
    let project = Project::new(&[CONFIG, ("package.json", "{\"devDependencies\": {\"vitest\": \"1\"}}\n")]);
    project.write("pyproject.toml", "[project]\nname = \"shop\"\ndependencies = [\"pytest-vibranium\"]\n");
    let output = project.vc(&["build"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("error[V5122]: no Vibranium SDK in this project"), "{}", said(&output));
    assert!(said(&output).contains("npm install --save-dev @v007m/vibranium-sdk"), "{}", said(&output));
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use crate::{CONFIG, Project, said};

    const PACKAGE: (&str, &str) = ("package.json", "{\"devDependencies\": {\"@v007m/vibranium-sdk\": \"^0.1\"}}\n");
    const SDK: &str = "node_modules/@v007m/vibranium-sdk";
    const PYPROJECT: (&str, &str) = ("pyproject.toml", "[dependency-groups]\ntest = [\"vibranium>=0.1\"]\n");

    /// A fake runtime at `path` that appends its name, arguments, folder and `VIBRANIUM_BIN` to
    /// `<path>.log`, then exits with the code in `<path>.code`.
    fn fake(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let log = path.with_extension("log");
        let code = path.with_extension("code");
        let script = format!(
            "#!/bin/sh\nprintf '%s|' \"$(basename \"$0\")\" \"$@\" \"$PWD\" \"$VIBRANIUM_BIN\" >> '{}'\necho >> '{}'\nexit $(cat '{}' 2>/dev/null || echo 0)\n",
            log.display(),
            log.display(),
            code.display()
        );
        std::fs::write(path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        log
    }

    fn installed(project: &Project, bin: &str) {
        project.write(&format!("{SDK}/package.json"), &format!("{{\"bin\": {{\"vibranium-sdk\": \"{bin}\"}}}}\n"));
        project.write(&format!("{SDK}/dist/cli.js"), "// the SDK's cli\n");
    }

    fn vc(project: &Project, node: &Path, python: &Path, args: &[&str]) -> std::process::Output {
        let path = format!("{}:{}", node.parent().unwrap().display(), std::env::var("PATH").unwrap());
        let mut command = project.process(args);
        command.env("PATH", path).env("VIBRANIUM_PYTHON", python).env_remove("VIRTUAL_ENV");
        command.output().unwrap()
    }

    #[test]
    fn node_runs_the_installed_bin_and_python_the_module_from_the_root_and_the_worst_code_wins() {
        let project = Project::new(&[CONFIG, PACKAGE, PYPROJECT]);
        installed(&project, "./dist/cli.js");
        let (node, python) = (project.home().join("bin/node"), project.home().join("py/python"));
        let (node_log, python_log) = (fake(&node), fake(&python));
        let output = vc(&project, &node, &python, &["build", "--portable"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        let root = std::fs::canonicalize(project.path()).unwrap();
        let node_said = std::fs::read_to_string(&node_log).unwrap();
        let script = root.join(SDK).join("dist/cli.js");
        assert!(
            node_said.starts_with(&format!("node|{}|build|--portable|{}|", script.display(), root.display())),
            "{node_said}"
        );
        assert!(node_said.trim_end().ends_with("vc|"), "VIBRANIUM_BIN is this vc: {node_said}");
        let python_said = std::fs::read_to_string(&python_log).unwrap();
        assert!(
            python_said.starts_with(&format!("python|-m|vibranium|build|--portable|{}|", root.display())),
            "{python_said}"
        );
        std::fs::write(node.with_extension("code"), "1").unwrap();
        std::fs::write(python.with_extension("code"), "2").unwrap();
        assert_eq!(vc(&project, &node, &python, &["build"]).status.code(), Some(2), "2 is worse than 1");
        std::fs::write(python.with_extension("code"), "9").unwrap();
        let odd = vc(&project, &node, &python, &["build"]);
        assert_eq!(odd.status.code(), Some(70), "{}", said(&odd));
        assert!(said(&odd).contains("the Python SDK's build ended with exit code 9"), "{}", said(&odd));
    }

    #[test]
    fn a_bin_leading_outside_the_package_or_an_sdk_not_installed_is_refused_before_anything_starts() {
        let project = Project::new(&[CONFIG, PACKAGE]);
        let node = project.home().join("bin/node");
        let log = fake(&node);
        let missing = vc(&project, &node, &node, &["build"]);
        assert_eq!(missing.status.code(), Some(2));
        assert!(said(&missing).contains("@v007m/vibranium-sdk is not installed"), "{}", said(&missing));
        installed(&project, "../../../vibranium.config.yaml");
        let outside = vc(&project, &node, &node, &["build"]);
        assert_eq!(outside.status.code(), Some(2));
        assert!(said(&outside).contains("bin leads outside @v007m/vibranium-sdk"), "{}", said(&outside));
        assert!(!log.exists(), "node never started");
    }

    #[test]
    fn a_node_sdk_that_cannot_start_does_not_stop_the_python_build() {
        let project = Project::new(&[CONFIG, PACKAGE, PYPROJECT]);
        let (node, python) = (project.home().join("bin/node"), project.home().join("py/python"));
        let (node_log, python_log) = (fake(&node), fake(&python));
        let output = vc(&project, &node, &python, &["build"]);
        assert_eq!(output.status.code(), Some(2), "the refused Node build counts as 2: {}", said(&output));
        assert!(said(&output).contains("@v007m/vibranium-sdk is not installed"), "{}", said(&output));
        assert!(!node_log.exists(), "node never started");
        assert!(python_log.exists(), "the Python build still ran");
        std::fs::write(python.with_extension("code"), "9").unwrap();
        assert_eq!(vc(&project, &node, &python, &["build"]).status.code(), Some(70), "70 is worse than 2");
    }
}
