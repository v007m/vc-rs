//! `jwt` against the mock's `/jwt/verify`, which checks each token server side (D771): a token
//! vc mints with the shared secret is accepted from a bearer header and from `in: query`, and a
//! token signed with a wrong secret is refused. Neither the secret nor any token shows anywhere.

use vc_mock_server::{JWT_AUDIENCE, JWT_SECRET, MockHandle, MockServer};

use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, said};

/// The base64url of `{"typ":"JWT"`, which starts every token vc mints.
const TOKEN_START: &str = "eyJ0eXAiOiJKV1Qi";

const APIS: &str = concat!(
    "baseUrl: ${var.baseUrl}/jwt\napis:\n",
    "  - id: header\n    method: GET\n    path: /verify\n    auth: partner\n",
    "    expect:\n      status: 200\n      cel:\n",
    "        names the subject: response.body.claims.sub == 'tests'\n",
    "        lives five minutes: response.body.claims.exp - response.body.claims.iat == 300\n",
    "  - id: query\n    method: GET\n    path: /verify\n    auth: partnerQuery\n",
    "    expect:\n      status: 200\n      cel:\n        signs with HS256: response.body.header.alg == 'HS256'\n",
);

const TESTS: &str =
    "tests:\n  - id: sendsAHeaderToken\n    call: partner#header\n  - id: sendsAQueryToken\n    call: partner#query\n";

fn project() -> Project {
    let auth = |id: &str, extra: &str| {
        format!(
            "  - id: {id}\n    type: jwt\n    alg: HS256\n    key: ${{secret.PARTNER_SIGNING_KEY}}\n\
             \x20   claims: {{sub: tests, aud: {JWT_AUDIENCE}}}\n{extra}"
        )
    };
    let config = format!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{baseUrl: 'http://x'}}\n\
         history: {{bodies: all}}\nauth:\n{}{}",
        auth("partner", ""),
        auth("partnerQuery", "    in: query\n"),
    );
    Project::new(&[
        ("vibranium.config.yaml", &config),
        ("services/partner/partner.api.yaml", APIS),
        ("services/partner/signed.test.yaml", TESTS),
        (".env.schema", "# @sensitive\nPARTNER_SIGNING_KEY=\n"),
    ])
}

/// `vc run` against `server`, signing with `key`.
fn run(project: &Project, server: &MockHandle, key: &str) -> std::process::Output {
    let mut vc = project.run(&server.base_url(), &[]);
    vc.env("PARTNER_SIGNING_KEY", key).output().unwrap()
}

/// Every place a run leaves text: the history rows, the output and the `.vibranium` files.
fn seen(project: &Project, run: &std::process::Output) -> Vec<(String, String)> {
    let history = history_text(&project.path().join(".vibranium/history.db"));
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), said(run))];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    seen
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mock_accepts_what_jwt_mints_and_no_token_shows() {
    let server = MockServer::start().await.unwrap();
    let project = project();
    let run = run(&project, &server, JWT_SECRET);
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let seen = seen(&project, &run);
    assert!(seen[0].1.contains("\"sub\":\"tests\""), "the mock answered with the claims");
    assert_hidden(&seen, &[JWT_SECRET, TOKEN_START]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_refused_and_shown_nowhere() {
    let server = MockServer::start().await.unwrap();
    let project = project();
    let wrong = "Ma9Pv2Wk7Ct4Rx8Ln3Qz6Hd1Bj5Fs0Ye";
    let run = run(&project, &server, wrong);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let seen = seen(&project, &run);
    assert!(seen[0].1.contains("the signature does not verify"), "the mock refused the token");
    assert_hidden(&seen, &[wrong, TOKEN_START]);
}
