//! `oauth2TokenExchange` against the mock's token exchange grant: `subjectAuth` trades another
//! auth's token, which then shows nowhere, for the one the call sends, and a loop of token
//! sources is V2330 at check time.

use vc_mock_server::MockServer;

use crate::device::seen;
use crate::redaction::assert_hidden;
use crate::{Project, said};

/// `user` gets a token by client credentials; `orders` trades it, naming no client, for the
/// second token the mock issues, which `/auth/me` takes.
const AUTH: &str = "auth:\n\
                    \x20 - id: user\n    type: oauth2ClientCredentials\n    tokenUrl: ${var.baseUrl}/oauth/token\n\
                    \x20   clientId: vc-client\n    clientSecret: vc-secret\n\
                    \x20 - id: orders\n    type: oauth2TokenExchange\n    tokenUrl: ${var.baseUrl}/oauth/token\n\
                    \x20   subjectAuth: user\n    audience: orders\n";

fn project(auth: &str) -> Project {
    let config = format!(
        "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\nvars: {{baseUrl: 'http://x'}}\n\
         history: {{bodies: all}}\n{auth}"
    );
    let apis =
        "baseUrl: ${var.baseUrl}\napis:\n  - id: me\n    path: /auth/me\n    auth: orders\n    expect: {status: 200}\n";
    Project::new(&[
        ("vibranium.config.yaml", &config),
        ("services/orders/orders.api.yaml", apis),
        ("services/orders/exchange.test.yaml", "tests:\n  - id: sendsTheTradedToken\n    call: orders#me\n"),
    ])
}

#[tokio::test(flavor = "multi_thread")]
async fn the_subject_auths_token_is_traded_and_shows_nowhere() {
    let server = MockServer::start().await.unwrap();
    let project = project(AUTH);
    let run = project.run(&server.base_url(), &[]).output().unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    let stats = server.stats().await.unwrap();
    assert_eq!((stats.logins, stats.count("POST /oauth/token")), (2, 2), "one token each: {stats:?}");
    assert_eq!(stats.count("GET /auth/me"), 1, "{stats:?}");
    assert_hidden(&seen(&project, &run), &["mock-token-1", "mock-token-2", "vc-secret"]);
}

#[test]
fn a_loop_of_token_sources_is_v2330() {
    let looped = "auth:\n\
                  \x20 - id: user\n    type: oauth2TokenExchange\n    tokenUrl: http://id/token\n    subjectAuth: orders\n\
                  \x20 - id: orders\n    type: oauth2TokenExchange\n    tokenUrl: http://id/token\n    subjectAuth: user\n";
    let check = project(looped).vc(&["check"]).output().unwrap();
    assert_eq!(check.status.code(), Some(2), "an error stops the check: {}", said(&check));
    assert!(said(&check).contains("V2330") && said(&check).contains("user → orders → user"), "{}", said(&check));
}
