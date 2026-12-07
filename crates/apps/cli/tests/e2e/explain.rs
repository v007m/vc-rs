//! `vc explain <code|id>` prints a code's page anywhere and a test or api resolved for the
//! active profile; `vc config explain <key>` shows a value and the layer that set it (D180).

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;

use crate::{CONFIG, Project, USERS, said};

/// `vc <args>` in an empty folder: no project above it.
fn outside(args: &[&str]) -> (Command, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let mut vc = cargo_bin_cmd!("vc");
    vc.current_dir(folder.path()).args(args).env("NO_COLOR", "1").env("HOME", folder.path());
    (vc, folder)
}

#[test]
fn a_code_is_explained_outside_any_project() {
    let (mut vc, _folder) = outside(&["explain", "V2003"]);
    let output = vc.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("V2003: Unknown api or test\n"), "{stdout}");
    assert!(stdout.contains("\nWrong\n") && stdout.contains("\nRight\n") && !stdout.contains("```"), "{stdout}");
}

#[test]
fn a_lowercase_code_is_the_same_code() {
    let (mut vc, _folder) = outside(&["explain", "v2101"]);
    let output = vc.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("V2101: "), "{}", said(&output));
}

#[test]
fn an_unknown_code_exits_2() {
    let (mut vc, _folder) = outside(&["explain", "V9999"]);
    let output = vc.output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("V9999"), "{}", said(&output));
}

#[test]
fn an_api_is_resolved_for_the_active_profile() {
    let project = Project::new(&[CONFIG, USERS]);
    let output = project.vc(&["explain", "users#list", "--set", "vars.baseUrl=http://api.test"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("profile  dev\n") && stdout.contains("GET http://api.test/users\n"), "{stdout}");
}

#[test]
fn an_unknown_id_names_the_closest() {
    let project = Project::new(&[CONFIG, USERS]);
    let output = project.vc(&["explain", "users#lst"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("users#list"), "{}", said(&output));
}

#[test]
fn config_explain_names_the_layer_that_won() {
    let project = Project::new(&[CONFIG, USERS]);
    let output = project.vc(&["config", "explain", "vars.baseUrl", "--set", "vars.baseUrl=http://y"]).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("vars.baseUrl = http://y  (--set)\n"), "{stdout}");
    assert!(stdout.contains("over http://x  (vibranium.config.yaml)"), "{stdout}");
    project
        .vc(&["config", "explain", "defaults.timeout"])
        .assert()
        .code(0)
        .stdout("defaults.timeout = 30s  (built-in)\n");
}

#[test]
fn config_explain_refuses_an_unknown_key() {
    let project = Project::new(&[CONFIG]);
    let output = project.vc(&["config", "explain", "defaults.timout"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(said(&output).contains("defaults.timeout"), "{}", said(&output));
}

/// The files of the `## <section>` of an explain page: each fenced block whose first line is
/// `# file: <path>`, as (path, text).
fn page_files(page: &str, section: &str) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let (mut in_section, mut lines) = (false, page.lines());
    while let Some(line) = lines.next() {
        if let Some(title) = line.strip_prefix("## ") {
            in_section = title.trim() == section;
        } else if in_section && line.starts_with("```") {
            let body: Vec<&str> = lines.by_ref().take_while(|line| !line.starts_with("```")).collect();
            if let Some(path) = body.first().and_then(|first| first.strip_prefix("# file: ")) {
                files.push((path.to_owned(), body[1..].iter().fold(String::new(), |text, line| text + line + "\n")));
            }
        }
    }
    files
}

/// The V5 pages whose Wrong project runs with no service: running it prints the page's code.
/// V5113 is on neither list: it shows only where no OS keychain gives a key, and a Linux CI's
/// kernel keyring does.
const RUNS_OFFLINE: [&str; 2] = ["V5106", "V5109"];

/// The V5 pages whose Wrong project runs against the demo, which the mock server stands in for:
/// each api file with no `baseUrl` gets the server's. A page whose Wrong project needs a real
/// service, a plugin or a secret is on neither list.
const RUNS_AGAINST_THE_DEMO: [&str; 6] = ["V5101", "V5102", "V5108", "V5112", "V5116", "V5123"];

/// `vc run` in the Wrong project of `code`'s explain page, as the page's reader would, with
/// `base` as the base URL of each api file that names none; what it printed.
fn run_wrong_project(code: &str, base: Option<&str>) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../diagnostics/explain/{code}.md"));
    let files = page_files(&std::fs::read_to_string(path).unwrap(), "Wrong");
    assert!(!files.is_empty(), "{code}: the Wrong section holds no file");
    let project = Project::new(&[]);
    let config = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";
    if !files.iter().any(|(path, _)| path.starts_with("vibranium.config")) {
        project.write("vibranium.config.yaml", config);
    }
    for (path, text) in &files {
        let text = match base {
            Some(base) if path.ends_with(".api.yaml") && !text.contains("baseUrl") => {
                format!("baseUrl: {base}\n{text}")
            }
            _ => text.clone(),
        };
        project.write(path, &text);
    }
    said(&project.vc(&["run"]).timeout(std::time::Duration::from_secs(30)).output().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_v5_pages_wrong_project_prints_its_own_code_when_it_runs() {
    let server = vc_mock_server::MockServer::start().await.unwrap();
    let base = server.base_url();
    let ran = tokio::task::spawn_blocking(move || {
        let offline = RUNS_OFFLINE.iter().map(|code| (*code, run_wrong_project(code, None)));
        let demo = RUNS_AGAINST_THE_DEMO.iter().map(|code| (*code, run_wrong_project(code, Some(&base))));
        offline.chain(demo).collect::<Vec<_>>()
    })
    .await
    .unwrap();
    let missing: Vec<String> =
        ran.iter().filter(|(code, said)| !said.contains(code)).map(|(code, said)| format!("{code}:\n{said}")).collect();
    assert!(missing.is_empty(), "a run of the Wrong project never prints its own code:\n{}", missing.join("\n"));
}
