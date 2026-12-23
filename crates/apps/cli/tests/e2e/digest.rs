//! `digest` against the mock's `/digest/…`, which checks each answer server side: the challenge
//! is answered once and then up front, every algorithm and qop the mock offers is answered, a
//! stale nonce is answered again, and a wrong password costs two requests and shows nowhere.

use vc_mock_server::{MockHandle, MockServer};

use crate::redaction::{assert_hidden, files, history_text};
use crate::{Project, said};

const PASSWORD: &str = "lovelace";

/// One call per algorithm and qop, then `GET /digest/SHA-256/auth` twice more.
const APIS: &str = concat!(
    "baseUrl: ${var.baseUrl}/digest\nauth: mock\napis:\n",
    "  - id: md5\n    path: /MD5/auth\n    expect: {status: 200, body: {match: {user: ada, qop: auth}}}\n",
    "  - id: md5Sess\n    method: POST\n    path: /MD5-sess/auth-int\n    query: {x: '1'}\n    body: {a: 1}\n",
    "    expect: {status: 200, body: {match: {qop: auth-int}}}\n",
    "  - id: sha256\n    path: /SHA-256/auth\n    expect: {status: 200}\n",
    "  - id: sha512\n    path: /SHA-512-256-sess/auth\n    expect: {status: 200}\n",
    "  - id: legacy\n    path: /MD5/none\n    expect: {status: 200}\n",
    "  - id: stale\n    path: /SHA-256/auth\n    query: {uses: '1', next: '0'}\n    expect: {status: 200}\n",
);

const TESTS: &str = concat!(
    "tests:\n",
    "  - id: answersEachAlgorithm\n    steps:\n",
    "      - call: users#md5\n      - call: users#md5Sess\n      - call: users#sha256\n",
    "      - call: users#sha512\n      - call: users#legacy\n",
    "      - call: users#stale\n      - call: users#stale\n",
);

fn project() -> Project {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n\
                  history: {bodies: all}\nauth:\n\
                  \x20 - id: mock\n    type: digest\n    username: ada\n    password: ${secret.MOCK_PASSWORD}\n";
    Project::new(&[
        ("vibranium.config.yaml", config),
        ("services/users/users.api.yaml", APIS),
        ("services/users/digest.test.yaml", TESTS),
        (".env.schema", "# @sensitive\nMOCK_PASSWORD=\n"),
    ])
}

fn run(project: &Project, server: &MockHandle, password: &str) -> std::process::Output {
    let mut vc = project.run(&server.base_url(), &[]);
    vc.env("MOCK_PASSWORD", password).output().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mock_accepts_every_answer_digest_sends() {
    let server = MockServer::start().await.unwrap();
    let project = project();
    let run = run(&project, &server, PASSWORD);
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let stats = server.stats().await.unwrap();
    let route = |method: &str| stats.count(&format!("{method} /digest/{{algorithm}}/{{qop}}"));
    assert!(route("GET") + route("POST") <= 14, "each origin path pays one challenge at most: {stats:?}");
    let history = history_text(&project.path().join(".vibranium/history.db"));
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), said(&run))];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    assert_hidden(&seen, &[PASSWORD]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_costs_two_requests_and_shows_nowhere() {
    let server = MockServer::start().await.unwrap();
    let project = project();
    let wrong = "Nf3Hd8Qs1Bm6Yc0Xe5Ju";
    let mut vc = project.run(&server.base_url(), &["users.digest#answersEachAlgorithm"]);
    let run = vc.env("MOCK_PASSWORD", wrong).output().unwrap();
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let stats = server.stats().await.unwrap();
    assert_eq!(stats.count("GET /digest/{algorithm}/{qop}"), 2, "one challenge, one answer: {stats:?}");
    assert!(said(&run).contains("401"), "{}", said(&run));
    let history = history_text(&project.path().join(".vibranium/history.db"));
    let mut seen = vec![("history.db rows".to_owned(), history), ("vc output".to_owned(), said(&run))];
    files(project.path().join(".vibranium").as_path(), &mut seen);
    assert_hidden(&seen, &[wrong, PASSWORD]);
}
