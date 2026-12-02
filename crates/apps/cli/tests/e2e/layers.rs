//! The config layers (D129, D182): the user config under the project's files, then profiles <
//! `.env` < `VIB_*` < `--set`, and `.env` under the process environment for `${env.X}`.

use std::fs;

use vc_mock_server::MockServer;

use crate::{CONFIG, Project, SCRIPTED};

const LAYERED: (&str, &str) = (
    "vibranium.config.yaml",
    "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n    vars: {a: profile, b: profile, c: profile, d: profile}\n\
     vars: {baseUrl: 'http://x', a: config, b: config, c: config, d: config}\n",
);

const ECHOES: (&str, &str) = (
    "services/scripted/layers.test.yaml",
    "tests:\n  - id: seesEveryLayer\n    call: scripted#echo\n    body:\n\
     \x20     a: ${var.a}\n      b: ${var.b}\n      c: ${var.c}\n      d: ${var.d}\n\
     \x20     fromFile: ${env.FROM_FILE}\n      shadowed: ${env.SHADOWED}\n\
     \x20   expect:\n      body:\n        match:\n          body:\n\
     \x20           {a: profile, b: dotenv, c: vib, d: set, fromFile: file, shadowed: process}\n",
);

#[tokio::test(flavor = "multi_thread")]
async fn each_layer_overrides_the_one_below() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[LAYERED, SCRIPTED, ECHOES]);
    project.write(".env", "VIB_VAR_b=dotenv\nVIB_VAR_c=dotenv\nVIB_VAR_d=dotenv\nFROM_FILE=file\nSHADOWED=file\n");
    let output = project
        .run(&server.base_url(), &["--set", "vars.d=set"])
        .env("VIB_VAR_c", "vib")
        .env("VIB_VAR_d", "vib")
        .env("SHADOWED", "process")
        .assert()
        .get_output()
        .clone();
    assert_eq!(output.status.code(), Some(0), "{}", crate::said(&output));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_config_counts_only_where_the_project_is_silent() {
    let server = MockServer::start().await.unwrap();
    let test = ("services/scripted/echo.test.yaml", "tests:\n  - id: echoes\n    call: scripted#echo\n");
    let project = Project::new(&[CONFIG, SCRIPTED, test]);
    let user = project.home().join("vibranium");
    fs::create_dir_all(&user).unwrap();
    fs::write(user.join("config.yaml"), "reports:\n  dir: from-user\n  formats: [junit]\nvars:\n  word: user\n")
        .unwrap();
    project.run(&server.base_url(), &[]).assert().code(0);
    assert!(project.path().join("from-user/1/junit.xml").is_file(), "the user's reports setting applies");
    project.run(&server.base_url(), &[]).env("VIB_REPORTS_DIR", "from-vib").assert().code(0);
    assert!(project.path().join("from-vib/2/junit.xml").is_file(), "`VIB_REPORTS_DIR` beats the user config");
}

#[test]
fn a_broken_user_config_is_reported_with_its_path() {
    let project = Project::new(&[CONFIG, SCRIPTED]);
    let user = project.home().join("vibranium");
    fs::create_dir_all(&user).unwrap();
    fs::write(user.join("config.yaml"), "reports: [unclosed\n").unwrap();
    let output = project.vc(&["plan"]).assert().code(2).get_output().clone();
    assert!(crate::said(&output).contains("config.yaml"), "{}", crate::said(&output));
}

/// A test that sets `d` itself and expects the echo to give back `expected`.
fn own_var(expected: &str) -> String {
    format!(
        "tests:\n  - id: ownsIt\n    call: scripted#echo\n    vars: {{d: test}}\n    body:\n      d: ${{var.d}}\n\
         \x20   expect:\n      body:\n        match:\n          body: {{d: {expected}}}\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn var_beats_the_tests_own_vars_where_set_does_not() {
    let server = MockServer::start().await.unwrap();
    let project = Project::new(&[LAYERED, SCRIPTED]);
    project.write("services/scripted/own.test.yaml", &own_var("test"));
    let set = project.run(&server.base_url(), &["--set", "vars.d=set"]).assert().get_output().clone();
    assert_eq!(set.status.code(), Some(0), "{}", crate::said(&set));
    let said = crate::said(&set);
    assert!(said.contains("`vars.d` set from outside is overridden by the test"), "{said}");
    assert!(said.contains("--var d=<value>"), "{said}");
    project.write("services/scripted/own.test.yaml", &own_var("cli"));
    let var = project.run(&server.base_url(), &["--var", "d=cli"]).assert().get_output().clone();
    assert_eq!(var.status.code(), Some(0), "{}", crate::said(&var));
    let both =
        project.run(&server.base_url(), &["--var", "d=cli", "--set", "vars.d=set"]).assert().get_output().clone();
    assert_eq!(both.status.code(), Some(0), "{}", crate::said(&both));
}

#[test]
fn a_var_without_a_value_is_refused() {
    let project = Project::new(&[LAYERED, SCRIPTED]);
    let output = project.vc(&["run", "--var", "oops"]).assert().code(2).get_output().clone();
    assert!(crate::said(&output).contains("var.oops"), "{}", crate::said(&output));
}

#[test]
fn run_and_load_both_take_var() {
    let project = Project::new(&[LAYERED, SCRIPTED]);
    for command in ["run", "load"] {
        let help = project.vc(&[command, "--help"]).assert().code(0).get_output().clone();
        assert!(crate::said(&help).contains("--var <NAME=VALUE>"), "{command}: {}", crate::said(&help));
    }
}
