//! `command:` actions through `sh -c` (D181): a non-zero exit fails the test with V5110, an
//! interpolated value stays one word, the child sees `.env` and the config vars, `repeat` runs
//! the command once per turn, and a line calling `vc` finds the running one when `PATH` has none.
//! The map form (D1149) runs `args` with no shell, in a `dir` that must stay inside the project
//! (V2212, V5140), with its own `env`, whose values drawn from a secret never show. Its
//! `exitCode`, `stdout` and `stderr` are checked in its `expect` and read by its `save` as
//! `${command.*}` (D1149); a check that reads a response is V2213 there, and `response` V2105.
//! A `background` program waits for its `ready` port, url or log line, fails with V5104 or V5110
//! when it is not ready, and is stopped by the test's cleanup, on Ctrl-C too.
#![cfg(unix)]

use std::fs;

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, SCRIPTED};

fn steps(lines: &str) -> (&'static str, String) {
    ("services/tools/shell.test.yaml", format!("tests:\n  - id: runsShell\n    steps:\n{lines}"))
}

#[test]
fn a_non_zero_exit_fails_the_test_with_v5110() {
    let (path, test) = steps("      - command: echo going down >&2; exit 3\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).assert().code(1).get_output().clone();
    let said = crate::said(&output);
    assert!(said.contains("V5110") && said.contains("exited with 3") && said.contains("going down"), "{said}");
}

#[test]
fn an_interpolated_value_is_one_shell_word() {
    let (path, test) = steps("      - command: echo ${var.word} > said.txt\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    project.vc(&["run", "--set", "vars.word=it's; touch pwned"]).assert().code(0);
    assert_eq!(fs::read_to_string(project.path().join("said.txt")).unwrap(), "it's; touch pwned\n");
    assert!(!project.path().join("pwned").exists(), "the value ran as a command");
}

#[test]
fn the_child_sees_dot_env_and_the_config_vars() {
    let (path, test) = steps("      - command: echo \"$FROM_FILE $VIB_VAR_word\" > env.txt\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    project.write(".env", "FROM_FILE=file\n");
    project.vc(&["run", "--set", "vars.word=set"]).assert().code(0);
    assert_eq!(fs::read_to_string(project.path().join("env.txt")).unwrap(), "file set\n");
}

#[test]
fn a_repeated_command_runs_once_per_turn() {
    let (path, test) =
        steps("      - command: echo ${iteration.index}/${iteration.count} >> turns.txt\n        repeat: 3\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    project.vc(&["run"]).assert().code(0);
    assert_eq!(fs::read_to_string(project.path().join("turns.txt")).unwrap(), "1/3\n2/3\n3/3\n");
}

#[test]
fn a_command_finds_the_running_vc_though_it_is_not_on_path() {
    let (path, test) = steps("      - command: vc --version > version.txt\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).env("PATH", "/usr/bin:/bin").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    let version = fs::read_to_string(project.path().join("version.txt")).unwrap();
    assert!(version.starts_with("vc "), "{version}");
}

#[test]
fn a_vc_already_on_path_is_still_the_one_a_command_finds() {
    use std::os::unix::fs::PermissionsExt;
    let (path, test) = steps("      - command: vc --version > version.txt\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let tools = tempfile::tempdir().unwrap();
    let other = tools.path().join("vc");
    fs::write(&other, "#!/bin/sh\necho \"the user's own vc\"\n").unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", tools.path().display());
    project.vc(&["run"]).env("PATH", path).assert().code(0);
    assert_eq!(fs::read_to_string(project.path().join("version.txt")).unwrap(), "the user's own vc\n");
}

#[test]
fn the_map_form_runs_args_without_a_shell_in_dir_with_env() {
    let (path, test) = steps(
        "      - command:\n          args: [sh, -c, 'echo $X > x.txt']\n          env: {X: hi}\n          dir: sub\n",
    );
    let project = Project::new(&[CONFIG, (path, &test)]);
    fs::create_dir(project.path().join("sub")).unwrap();
    let output = project.vc(&["run"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    assert_eq!(fs::read_to_string(project.path().join("sub/x.txt")).unwrap(), "hi\n");
}

#[test]
fn the_map_form_run_line_quotes_values_as_the_string_form_does() {
    let (path, test) = steps("      - command: {run: 'echo ${var.word} > said.txt', dir: sub}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    fs::create_dir(project.path().join("sub")).unwrap();
    project.vc(&["run", "--set", "vars.word=a; touch pwned"]).assert().code(0);
    assert_eq!(fs::read_to_string(project.path().join("sub/said.txt")).unwrap(), "a; touch pwned\n");
    assert!(!project.path().join("sub/pwned").exists(), "the value ran as a command");
}

#[test]
fn a_literal_dir_outside_the_project_is_v2212() {
    let (path, test) = steps("      - command: {run: echo hi, dir: ../out}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["check"]).output().unwrap();
    let said = crate::said(&output);
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("V2212") && said.contains("../out"), "{said}");
}

#[test]
fn a_rendered_dir_outside_the_project_is_v5140() {
    let (path, test) = steps("      - command: {run: touch escaped.txt, dir: '${var.word}'}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run", "--set", "vars.word=../"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5140"), "{said}");
    assert!(!project.path().join("../escaped.txt").exists(), "the command ran outside the project");
}

#[test]
fn a_dir_that_leads_outside_through_a_link_is_v5140() {
    let outside = tempfile::tempdir().unwrap();
    let (path, test) = steps("      - command: {run: touch escaped.txt, dir: out}\n");
    let project = Project::new(&[CONFIG, (path, &test)]);
    std::os::unix::fs::symlink(outside.path(), project.path().join("out")).unwrap();
    let output = project.vc(&["run"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5140"), "{said}");
    assert!(!outside.path().join("escaped.txt").exists(), "the command ran outside the project");
}

#[test]
fn a_value_made_from_a_secret_in_env_never_shows() {
    const TOKEN: &str = "sx7q-9vlk-tz3w-8prn";
    let (path, test) = steps(
        "      - command:\n          run: echo \"$TOKEN\" >&2; exit 3\n          env: {TOKEN: '${secret.API_TOKEN | upper}'}\n",
    );
    let schema = (".env.schema", "# the token\nAPI_TOKEN=\n");
    let project = Project::new(&[CONFIG, (path, &test), schema]);
    let output = project.vc(&["run"]).env("API_TOKEN", TOKEN).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5110") && said.contains("exited with 3"), "{said}");
    assert!(!said.contains(&TOKEN.to_uppercase()) && !said.contains(TOKEN), "{said}");
}

#[test]
fn stdout_and_the_exit_code_are_checked() {
    let (path, test) = steps(
        "      - command: echo migrated 4 tables\n        expect:\n          exitCode: 0\n          stdout: {$contains: 4 tables}\n          stderr: ''\n",
    );
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    let (path, test) = steps("      - command: echo migrated\n        expect: {stdout: {$regex: '^seeded'}}\n");
    let output = Project::new(&[CONFIG, (path, &test)]).vc(&["run"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5101") && said.contains("expect.stdout"), "{said}");
}

#[test]
fn an_exit_code_check_passes_on_the_code_it_names() {
    let (path, test) = steps(
        "      - command: echo going down >&2; exit 3\n        expect: {exitCode: 3, stderr: {$contains: down}}\n",
    );
    let project = Project::new(&[CONFIG, (path, &test)]);
    let output = project.vc(&["run"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
    let (path, test) = steps("      - command: exit 4\n        expect: {exitCode: 3}\n");
    let output = Project::new(&[CONFIG, (path, &test)]).vc(&["run"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5101") && said.contains("expected 3, got 4") && !said.contains("V5110"), "{said}");
}

#[test]
fn without_an_exit_code_check_a_nonzero_exit_is_still_v5110() {
    let (path, test) = steps("      - command: echo ok; exit 2\n        expect: {stdout: {$contains: ok}}\n");
    let output = Project::new(&[CONFIG, (path, &test)]).vc(&["run"]).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5110") && said.contains("exited with 2"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_saved_line_and_a_json_field_reach_a_later_call() {
    let server = MockServer::start().await.unwrap();
    let test = r#"tests:
  - id: sendsWhatItRead
    steps:
      - command: "echo '  v-42  '"
        save: {versionId: '${command.stdout | trim}'}
      - command: {args: [printf, '{"id": "u-7"}']}
        save: {user: '${command.stdout | fromJson}'}
      - call: scripted#echo
        body: {v: '${var.versionId}', u: '${var.user.id}'}
        expect: {body: {match: {body.v: v-42, body.u: u-7}}}
"#;
    let project = Project::new(&[CONFIG, SCRIPTED, ("services/scripted/read.test.yaml", test)]);
    let output = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
}

#[test]
fn a_response_check_on_a_command_and_a_command_check_on_a_call_are_v2213() {
    let (path, test) = steps("      - command: echo hi\n        expect: {status: 200}\n");
    let output = Project::new(&[CONFIG, (path, &test)]).vc(&["check"]).output().unwrap();
    let said = crate::said(&output);
    assert!(said.contains("V2213") && said.contains("`expect.status` does not apply to a `command:` action"), "{said}");
    let test = "tests:\n  - id: callsIt\n    call: scripted#echo\n    expect: {exitCode: 0}\n";
    let output =
        Project::new(&[CONFIG, SCRIPTED, ("services/scripted/exit.test.yaml", test)]).vc(&["check"]).output().unwrap();
    let said = crate::said(&output);
    assert!(said.contains("V2213") && said.contains("`exitCode` does not apply to an `http` api"), "{said}");
}

#[test]
fn a_command_save_reading_response_is_v2105() {
    let (path, test) = steps("      - command: echo hi\n        save: {got: '${response.body}'}\n");
    let output = Project::new(&[CONFIG, (path, &test)]).vc(&["check"]).output().unwrap();
    let said = crate::said(&output);
    assert_ne!(output.status.code(), Some(0), "{said}");
    assert!(said.contains("V2105") && said.contains("response"), "{said}");
}

#[test]
fn a_secret_a_command_prints_is_masked_in_a_failed_check() {
    const TOKEN: &str = "sx7q-9vlk-tz3w-8prn";
    let (path, test) = steps(
        "      - command:\n          run: echo \"token $TOKEN\"\n          env: {TOKEN: '${secret.API_TOKEN}'}\n        expect: {stdout: nope}\n",
    );
    let schema = (".env.schema", "# the token\nAPI_TOKEN=\n");
    let project = Project::new(&[CONFIG, (path, &test), schema]);
    let output = project.vc(&["run"]).env("API_TOKEN", TOKEN).output().unwrap();
    let said = crate::said(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("V5101") && said.contains("expect.stdout"), "{said}");
    assert!(!said.contains(TOKEN), "{said}");
}

/// Background `command:` steps (D1149): the program keeps running after its step, which waits
/// until it is ready, and the test's cleanup stops it. No process outlives the run.
mod background {
    use std::fs;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::steps;
    use crate::{CONFIG, Project, USERS};

    /// The pid the background program wrote to `pid.txt`.
    fn pid(project: &Project) -> String {
        fs::read_to_string(project.path().join("pid.txt")).unwrap().trim().to_owned()
    }

    /// Whether a process `pid` is still alive.
    fn alive(pid: &str) -> bool {
        Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
    }

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn a_log_ready_program_runs_through_the_test_and_its_cleanup_stops_it() {
        let (path, test) = steps(concat!(
            "      - command:\n          run: echo $$ > pid.txt; echo up and running; exec sleep 30\n",
            "          background: {ready: {log: up and running}}\n",
            "      - command: kill -0 $(cat pid.txt)\n",
        ));
        let project = Project::new(&[CONFIG, (path, &test)]);
        let started = Instant::now();
        let output = project.vc(&["run"]).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
        assert!(started.elapsed() < Duration::from_secs(15), "the stop waited for the program");
        assert!(!alive(&pid(&project)), "the background program outlived the run");
    }

    #[test]
    fn a_port_ready_server_answers_the_next_step() {
        let port = free_port();
        let (path, test) = steps(&format!(
            "      - command:\n          run: echo $$ > pid.txt; exec vc mock users --port {port}\n          background: {{ready: {{port: {port}}}}}\n      - call: users#list\n        expect: {{status: 200}}\n"
        ));
        let project = Project::new(&[CONFIG, USERS, (path, &test)]);
        let base = format!("vars.baseUrl=http://127.0.0.1:{port}");
        let output = project.vc(&["run", "--set", &base]).env("PATH", "/usr/bin:/bin").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
        assert!(!alive(&pid(&project)), "the background program outlived the run");
    }

    #[test]
    fn a_url_ready_server_is_ready_once_a_get_answers_2xx() {
        let port = free_port();
        let (path, test) = steps(&format!(
            "      - command:\n          args: [sh, -c, 'echo $$ > pid.txt; exec vc mock users --port {port}']\n          background: {{ready: {{url: 'http://127.0.0.1:{port}/users'}}, within: 20s}}\n      - call: users#list\n"
        ));
        let project = Project::new(&[CONFIG, USERS, (path, &test)]);
        let base = format!("vars.baseUrl=http://127.0.0.1:{port}");
        let output = project.vc(&["run", "--set", &base]).env("PATH", "/usr/bin:/bin").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
        assert!(!alive(&pid(&project)), "the background program outlived the run");
    }

    #[test]
    fn a_program_not_ready_in_time_is_v5104_and_is_stopped() {
        let (path, test) = steps(concat!(
            "      - command:\n          run: echo $$ > pid.txt; echo booting; exec sleep 30\n",
            "          background: {ready: {log: never says this}, within: 1s}\n",
        ));
        let project = Project::new(&[CONFIG, (path, &test)]);
        let started = Instant::now();
        let output = project.vc(&["run"]).output().unwrap();
        let said = crate::said(&output);
        assert_eq!(output.status.code(), Some(1), "{said}");
        assert!(started.elapsed() < Duration::from_secs(15), "{said}");
        assert!(said.contains("V5104") && said.contains("not ready within 1s") && said.contains("booting"), "{said}");
        assert!(!alive(&pid(&project)), "the background program outlived the run");
    }

    #[test]
    fn a_program_that_exits_before_it_is_ready_is_v5110_with_its_output_masked() {
        const TOKEN: &str = "sx7q-9vlk-tz3w-8prn";
        let (path, test) = steps(concat!(
            "      - command:\n          run: echo \"bad config $TOKEN\" >&2; exit 4\n",
            "          env: {TOKEN: '${secret.API_TOKEN}'}\n          background: {ready: {port: 9}}\n",
        ));
        let schema = (".env.schema", "# the token\nAPI_TOKEN=\n");
        let project = Project::new(&[CONFIG, (path, &test), schema]);
        let output = project.vc(&["run"]).env("API_TOKEN", TOKEN).output().unwrap();
        let said = crate::said(&output);
        assert_eq!(output.status.code(), Some(1), "{said}");
        assert!(said.contains("V5110") && said.contains("exited with 4 before it was ready"), "{said}");
        assert!(said.contains("bad config") && !said.contains(TOKEN), "{said}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ctrl_c_exits_130_and_still_stops_the_program() {
        let (path, test) = steps(concat!(
            "      - command:\n          run: echo $$ > pid.txt; echo up; exec sleep 30\n",
            "          background: {ready: {log: up}}\n",
            "      - command: touch waiting.txt; sleep 20\n",
        ));
        let project = Project::new(&[CONFIG, (path, &test)]);
        let mut vc = Command::new(env!("CARGO_BIN_EXE_vc"));
        vc.current_dir(project.path()).args(["run"]);
        vc.env("NO_COLOR", "1").env("HOME", project.home()).env("XDG_CONFIG_HOME", project.home());
        let child = vc.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let started = Instant::now();
        while !project.path().join("waiting.txt").exists() {
            assert!(started.elapsed() < Duration::from_secs(20), "the second step never started");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let background = pid(&project);
        assert!(alive(&background));
        assert!(Command::new("kill").args(["-INT", &child.id().to_string()]).status().unwrap().success());
        let output = tokio::task::spawn_blocking(move || child.wait_with_output()).await.unwrap().unwrap();
        assert_eq!(output.status.code(), Some(130), "{}", crate::said(&output));
        assert!(started.elapsed() < Duration::from_secs(15), "{}", crate::said(&output));
        assert!(!alive(&background), "the background program outlived the run");
    }

    #[test]
    fn a_background_step_with_retry_or_expect_is_v2213() {
        for (key, lines) in [
            ("retry", "        retry: 2\n"),
            ("expect", "        expect: {exitCode: 0}\n"),
            ("save", "        save: {out: '${command.stdout}'}\n"),
        ] {
            let (path, test) =
                steps(&format!("      - command: {{run: sleep 30, background: {{ready: {{port: 8080}}}}}}\n{lines}"));
            let output = Project::new(&[CONFIG, (path, &test)]).vc(&["check"]).output().unwrap();
            let said = crate::said(&output);
            assert_ne!(output.status.code(), Some(0), "{said}");
            let refused = format!("`{key}` does not apply to a background `command:` action");
            assert!(said.contains("V2213") && said.contains(&refused), "{said}");
        }
    }

    #[test]
    fn an_unknown_ready_kind_or_two_of_them_is_v2201() {
        for ready in ["{tcp: 8080}", "{port: 8080, log: up}", "{}"] {
            let (path, test) = steps(&format!("      - command: {{run: sleep 30, background: {{ready: {ready}}}}}\n"));
            let output = Project::new(&[CONFIG, (path, &test)]).vc(&["check"]).output().unwrap();
            let said = crate::said(&output);
            assert_ne!(output.status.code(), Some(0), "{said}");
            assert!(said.contains("V2201"), "{ready}: {said}");
        }
    }
}
