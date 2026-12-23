//! `oauth2DeviceCode` against the mock's `/oauth/device` and `/oauth/token`: with nobody at a
//! terminal, or with `CI` set, a sign-in fails with V5114 and its help, showing no code and
//! polling nothing; a `refreshToken` from a secret signs in with nobody there and shows nowhere.

use vc_mock_server::MockServer;

use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, said};

/// The end of the help a refused device sign-in gives.
const HELP: &str = "set `refreshToken` from a secret in your CI profile";

/// One `tv` device-code auth with the `refresh` line after its keys, and a test reading
/// `/auth/me` with it.
fn project(refresh: &str) -> Project {
    let config = format!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{baseUrl: 'http://x'}}\n\
         history: {{bodies: all}}\nauth:\n\
         \x20 - id: tv\n    type: oauth2DeviceCode\n    deviceAuthorizationUrl: ${{var.baseUrl}}/oauth/device\n\
         \x20   tokenUrl: ${{var.baseUrl}}/oauth/token\n    clientId: vc-public\n{refresh}"
    );
    let apis =
        "baseUrl: ${var.baseUrl}\napis:\n  - id: me\n    path: /auth/me\n    auth: tv\n    expect: {status: 200}\n";
    let schema = if refresh.is_empty() { "" } else { "# @sensitive\nTV_REFRESH=\n" };
    Project::new(&[
        ("vibranium.config.yaml", &config),
        ("services/tv/tv.api.yaml", apis),
        ("services/tv/device.test.yaml", "tests:\n  - id: readsMe\n    call: tv#me\n"),
        (".env.schema", schema),
    ])
}

/// What the run wrote and said, for [`assert_hidden`].
pub fn seen(project: &Project, run: &std::process::Output) -> Vec<(String, String)> {
    let history = history_text(&project.path().join(".vibranium/history.db"));
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), said(run))];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    seen
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nobody_at_a_terminal_a_sign_in_is_v5114_and_shows_no_code() {
    let server = MockServer::start().await.unwrap();
    let project = project("");
    for ci in [None, Some("true")] {
        let mut vc = project.run(&server.base_url(), &[]);
        match ci {
            Some(ci) => vc.env("CI", ci),
            None => vc.env_remove("CI"),
        };
        let run = vc.output().unwrap();
        let out = said(&run);
        assert_eq!(run.status.code(), Some(1), "{out}");
        assert!(out.contains("V5114") && out.contains(HELP), "{ci:?}: {out}");
        assert!(!out.contains("Sign in for") && !out.contains("/oauth/device/verify"), "never prompts: {out}");
        assert_hidden(&seen(&project, &run), &["Dq7v1-dc9Xw", "MOCK-0001", "Dq7v2-dc9Xw", "MOCK-0002"]);
    }
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count("POST /oauth/token"), 0, "no code is polled for: {stats:?}");
    assert_eq!(stats.count("GET /auth/me"), 0, "the call is not sent: {stats:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_token_from_a_secret_signs_in_with_nobody_there_and_shows_nowhere() {
    let server = MockServer::start().await.unwrap();
    let refresh = server.refresh_token().await.unwrap();
    let project = project("    refreshToken: ${secret.TV_REFRESH}\n");
    let mut vc = project.run(&server.base_url(), &[]);
    let run = vc.env("TV_REFRESH", &refresh).env("CI", "true").output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let stats = server.stats().await.unwrap();
    assert_eq!((stats.count("POST /oauth/device"), stats.count("GET /auth/me")), (0, 1), "{stats:?}");
    assert_hidden(&seen(&project, &run), &[&refresh, "mock-refresh-2"]);
}
