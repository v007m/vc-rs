//! `jwt` against the mock's `/jwt/verify`, which checks each token server side (D771): a token
//! vc mints with the shared secret is accepted from a bearer header and from `in: query`, and a
//! token signed with a wrong secret is refused. Neither the secret nor any token shows anywhere.
//! `oauth2JwtBearer` and a `clientAssertion` post signed JWTs to the mock's `/jwt/token`
//! (RFC 7523), which checks them the same way and answers with a token `/jwt/verify` accepts.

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

/// The base64url of `{"alg":"HS256","typ":"at+jwt"}`, which starts every token the mock's
/// `/jwt/token` issues.
const ACCESS_START: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6ImF0K2p3dCJ9";

const GRANT_APIS: &str = concat!(
    "baseUrl: ${var.baseUrl}/jwt\napis:\n",
    "  - id: bearer\n    method: GET\n    path: /verify\n    auth: serviceAccount\n",
    "    expect:\n      status: 200\n      cel:\n",
    "        took the bearer grant: response.body.claims.grant == 'jwt-bearer'\n",
    "        names the assertion's subject: response.body.claims.sub == 'reports'\n",
    "  - id: client\n    method: GET\n    path: /verify\n    auth: signedClient\n",
    "    expect:\n      status: 200\n      cel:\n",
    "        took the client assertion: response.body.claims.grant == 'client-assertion'\n",
    "        names the client: response.body.claims.sub == 'partner-cli'\n",
);

const GRANT_TESTS: &str = "tests:\n  - id: earnsATokenWithAnAssertion\n    call: partner#bearer\n\
                           \x20 - id: authenticatesWithASignedJwt\n    call: partner#client\n";

/// `oauth2JwtBearer` (its `aud` left to default to `tokenUrl`) and an `oauth2ClientCredentials`
/// client that signs a `clientAssertion` instead of sending a secret.
fn grants() -> Project {
    let config = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {baseUrl: 'http://x'}\n\
                  history: {bodies: all}\nauth:\n\
                  \x20 - id: serviceAccount\n    type: oauth2JwtBearer\n    tokenUrl: ${var.baseUrl}/jwt/token\n\
                  \x20   alg: HS256\n    key: ${secret.PARTNER_SIGNING_KEY}\n\
                  \x20   claims: {iss: reports@partner.test, sub: reports}\n\
                  \x20 - id: signedClient\n    type: oauth2ClientCredentials\n    tokenUrl: ${var.baseUrl}/jwt/token\n\
                  \x20   clientId: partner-cli\n    clientAssertion:\n      alg: HS256\n\
                  \x20     key: ${secret.PARTNER_SIGNING_KEY}\n      expiresIn: 30s\n";
    Project::new(&[
        ("vibranium.config.yaml", config),
        ("services/partner/partner.api.yaml", GRANT_APIS),
        ("services/partner/granted.test.yaml", GRANT_TESTS),
        (".env.schema", "# @sensitive\nPARTNER_SIGNING_KEY=\n"),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn signed_grants_and_client_assertions_earn_tokens_and_none_shows() {
    let server = MockServer::start().await.unwrap();
    let project = grants();
    let run = run(&project, &server, JWT_SECRET);
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let seen = seen(&project, &run);
    assert!(seen[0].1.contains("\"grant\":\"client-assertion\""), "the mock answered with the claims");
    assert_hidden(&seen, &[JWT_SECRET, TOKEN_START, ACCESS_START]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_grant_signed_with_a_wrong_key_is_refused_and_shown_nowhere() {
    let server = MockServer::start().await.unwrap();
    let project = grants();
    let wrong = "Ma9Pv2Wk7Ct4Rx8Ln3Qz6Hd1Bj5Fs0Ye";
    let run = run(&project, &server, wrong);
    assert_eq!(run.status.code(), Some(1), "{}", said(&run));
    let output = said(&run);
    assert!(output.contains("V5114"), "both auths fail before the call: {output}");
    assert_hidden(&seen(&project, &run), &[wrong, TOKEN_START]);
}
