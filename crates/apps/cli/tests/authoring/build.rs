//! `vc build` hands off to the SDK the project lists (D335, D1080, D1901): Node through the
//! installed package's `vibranium-sdk` bin, Python through `<python> -m vibranium`, Go through
//! `go run …/cmd/vibranium-build`, each from the root with `VIBRANIUM_BIN` set; 0, 1, 2 and 130 pass through, other codes are 70, and the worst wins.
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
    assert!(said(&output).contains("go get github.com/v007m/vc-rs/sdks/go"), "{}", said(&output));
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use crate::{CONFIG, Project, USERS, said};

    const PACKAGE: (&str, &str) = ("package.json", "{\"devDependencies\": {\"@v007m/vibranium-sdk\": \"^0.1\"}}\n");
    const SDK: &str = "node_modules/@v007m/vibranium-sdk";
    const PYPROJECT: (&str, &str) = ("pyproject.toml", "[dependency-groups]\ntest = [\"vibranium>=0.1\"]\n");
    const VENDORED: (&str, &str) = ("vendor/modules.txt", "# github.com/v007m/vc-rs/sdks/go v0.5.0\n");
    const ENTRY: (&str, &str) =
        ("services/users/users_test.go", "package users\n\nfunc TestVibranium(t *testing.T) {}\n");
    const GO_MOD: (&str, &str) = ("go.mod", "module shop\n\nrequire github.com/v007m/vc-rs/sdks/go v0.5.0\n");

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

    #[test]
    fn go_runs_the_build_entry_the_go_mod_requires_after_python_and_130_stops_it() {
        let project = Project::new(&[CONFIG, PYPROJECT, GO_MOD]);
        let (go, python) = (project.home().join("bin/go"), project.home().join("py/python"));
        let (go_log, python_log) = (fake(&go), fake(&python));
        let output = vc(&project, &go, &python, &["build", "--portable"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        let root = std::fs::canonicalize(project.path()).unwrap();
        let go_said = std::fs::read_to_string(&go_log).unwrap();
        let entry = "github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build";
        assert!(go_said.starts_with(&format!("go|run|{entry}|build|--portable|{}|", root.display())), "{go_said}");
        assert!(go_said.trim_end().ends_with("vc|"), "VIBRANIUM_BIN is this vc: {go_said}");
        assert!(python_log.exists(), "Python built first");
        let script = |body: &str| {
            std::fs::write(&go, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&go, std::fs::Permissions::from_mode(0o755)).unwrap();
            vc(&project, &go, &python, &["build"])
        };
        let named = script("echo 'vibranium-build: exit 2'; echo 'go run: exit status 2' >&2; exit 1");
        assert_eq!(named.status.code(), Some(2), "the entry's own code, not go run's 1: {}", said(&named));
        let never = script("echo 'cannot find module' >&2; exit 1");
        assert_eq!(never.status.code(), Some(2), "{}", said(&never));
        assert!(said(&never).contains("the Go SDK's build did not start"), "{}", said(&never));
        fake(&go);
        std::fs::write(python.with_extension("code"), "130").unwrap();
        std::fs::remove_file(&go_log).unwrap();
        assert_eq!(vc(&project, &go, &python, &["build"]).status.code(), Some(130));
        assert!(!go_log.exists(), "an interrupted build stops the next");
    }

    #[test]
    fn a_vendored_go_module_needs_the_build_entry_as_a_tool_and_is_refused_before_go_starts_without_it() {
        let project = Project::new(&[CONFIG, GO_MOD, VENDORED, ENTRY]);
        let go = project.home().join("bin/go");
        let log = fake(&go);
        let refused = vc(&project, &go, &go, &["build"]);
        assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
        assert!(
            said(&refused).contains("go get -tool github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build"),
            "{}",
            said(&refused)
        );
        assert!(!log.exists(), "go never started");
        project.write("go.mod", &format!("{}\ntool github.com/v007m/vc-rs/sdks/go/cmd/vibranium-build\n", GO_MOD.1));
        let built = vc(&project, &go, &go, &["build"]);
        assert_eq!(built.status.code(), Some(0), "{}", said(&built));
        assert!(log.exists(), "go ran the vendored tool");
    }

    #[test]
    fn a_project_with_no_go_build_entry_in_a_vendored_go_module_skips_the_go_build() {
        let project = Project::new(&[CONFIG, PYPROJECT, GO_MOD, VENDORED, ("tools/gen_test.go", "package tools\n")]);
        let (go, python) = (project.home().join("bin/go"), project.home().join("py/python"));
        let (go_log, python_log) = (fake(&go), fake(&python));
        let output = vc(&project, &go, &python, &["build"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        assert!(python_log.exists(), "the Python build ran");
        assert!(!go_log.exists(), "nothing for Go to build, so go never started");
    }

    #[test]
    fn a_vendored_go_module_listing_the_sdk_with_no_test_vibranium_yet_has_nothing_to_build_and_passes() {
        let project = Project::new(&[CONFIG, GO_MOD, VENDORED]);
        let go = project.home().join("bin/go");
        let log = fake(&go);
        let output = vc(&project, &go, &go, &["build"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        assert!(said(&output).contains("the Go SDK has nothing to build"), "{}", said(&output));
        assert!(!said(&output).contains("V5122"), "the project lists an SDK: {}", said(&output));
        assert!(!log.exists(), "go never started");
    }

    /// Where the `go.mod` requiring the Go SDK is: the project root's own, or the folder above.
    #[derive(Clone, Copy)]
    enum Module {
        Own,
        Above,
    }

    /// The root's other manifest: none, a `pyproject.toml` listing `vibranium`, or a
    /// `package.json` that does not list the Node SDK.
    #[derive(Clone, Copy)]
    enum Other {
        Nothing,
        Python,
        Package,
    }

    /// One case of the Go SDK's detection, and what `vc build` and `vc sdk generate` do with it.
    struct Case {
        module: Module,
        other: Other,
        vendored: bool,
        entry: bool,
        /// `vc build`'s exit code, whether `go` and Python started, and a line it says.
        code: i32,
        ran: (bool, bool),
        says: &'static str,
        /// The file `vc sdk generate` writes; none when it cannot tell which SDK (exit 2).
        generates: Option<&'static str>,
    }

    const GO_FILE: Option<&str> = Some("vcgen/users/users.go");
    const NOTHING: &str = "the Go SDK has nothing to build";
    const NO_TOOL: &str = "go get -tool";

    #[rustfmt::skip]
    const CASES: [Case; 14] = [
        Case { module: Module::Own, other: Other::Nothing, vendored: false, entry: false, code: 0, ran: (true, false), says: "", generates: GO_FILE },
        Case { module: Module::Own, other: Other::Nothing, vendored: false, entry: true, code: 0, ran: (true, false), says: "", generates: GO_FILE },
        Case { module: Module::Own, other: Other::Nothing, vendored: true, entry: false, code: 0, ran: (false, false), says: NOTHING, generates: GO_FILE },
        Case { module: Module::Own, other: Other::Nothing, vendored: true, entry: true, code: 2, ran: (false, false), says: NO_TOOL, generates: GO_FILE },
        Case { module: Module::Own, other: Other::Python, vendored: false, entry: true, code: 0, ran: (true, true), says: "", generates: None },
        Case { module: Module::Own, other: Other::Python, vendored: true, entry: false, code: 0, ran: (false, true), says: NOTHING, generates: None },
        Case { module: Module::Own, other: Other::Package, vendored: false, entry: true, code: 0, ran: (true, false), says: "", generates: None },
        Case { module: Module::Above, other: Other::Nothing, vendored: false, entry: false, code: 0, ran: (true, false), says: "", generates: GO_FILE },
        Case { module: Module::Above, other: Other::Nothing, vendored: false, entry: true, code: 0, ran: (true, false), says: "", generates: GO_FILE },
        Case { module: Module::Above, other: Other::Nothing, vendored: true, entry: false, code: 0, ran: (false, false), says: NOTHING, generates: GO_FILE },
        Case { module: Module::Above, other: Other::Nothing, vendored: true, entry: true, code: 2, ran: (false, false), says: NO_TOOL, generates: GO_FILE },
        Case { module: Module::Above, other: Other::Python, vendored: false, entry: true, code: 0, ran: (false, true), says: "", generates: Some("vc_gen/__init__.py") },
        Case { module: Module::Above, other: Other::Python, vendored: true, entry: true, code: 0, ran: (false, true), says: "", generates: Some("vc_gen/__init__.py") },
        Case { module: Module::Above, other: Other::Package, vendored: false, entry: true, code: 2, ran: (false, false), says: "V5122", generates: Some("vc.gen.ts") },
    ];

    /// The case's project, and its root: the project folder, or `api/` below the module.
    fn laid_out(case: &Case) -> (Project, &'static str) {
        let project = Project::new(&[]);
        let root = match case.module {
            Module::Own => "",
            Module::Above => "api/",
        };
        let mut files = vec![CONFIG, USERS];
        files.extend(case.entry.then_some(ENTRY));
        files.extend(match case.other {
            Other::Nothing => None,
            Other::Python => Some(PYPROJECT),
            Other::Package => Some(("package.json", "{\"devDependencies\": {\"prettier\": \"3\"}}\n")),
        });
        for (path, text) in files {
            project.write(&format!("{root}{path}"), text);
        }
        project.write(GO_MOD.0, GO_MOD.1);
        if case.vendored {
            project.write(VENDORED.0, VENDORED.1);
        }
        (project, root)
    }

    #[test]
    fn the_root_s_own_manifest_wins_over_a_go_mod_above_it_and_a_listed_go_sdk_with_nothing_to_build_passes() {
        for (row, case) in CASES.iter().enumerate() {
            let (project, root) = laid_out(case);
            let (go, python) = (project.home().join("bin/go"), project.home().join("py/python"));
            let (go_log, python_log) = (fake(&go), fake(&python));
            let path = format!("{}:{}", go.parent().unwrap().display(), std::env::var("PATH").unwrap());
            let mut command = project.process(&["build"]);
            command.current_dir(project.path().join(root)).env("PATH", path);
            let built = command.env("VIBRANIUM_PYTHON", &python).env_remove("VIRTUAL_ENV").output().unwrap();
            let told = said(&built);
            assert_eq!(built.status.code(), Some(case.code), "row {row}: {told}");
            assert_eq!((go_log.exists(), python_log.exists()), case.ran, "row {row}: {told}");
            assert!(told.contains(case.says), "row {row}: {told}");
            assert_eq!(told.contains("V5122"), case.says == "V5122", "row {row}: {told}");
            let mut generate = project.process(&["sdk", "generate"]);
            let generated = generate.current_dir(project.path().join(root)).output().unwrap();
            let wrote = case.generates.map(|file| project.exists(&format!("{root}{file}")));
            let expected = case.generates.map_or(Some(2), |_| Some(0));
            assert_eq!(generated.status.code(), expected, "row {row}: {}", said(&generated));
            assert!(wrote.unwrap_or(true), "row {row}: {:?} written", case.generates);
        }
    }
}
