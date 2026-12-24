//! The token exchange rules (V1005, V2214, V2211, V2302), the needs of the new auth types, and
//! the credentials written as text that every excerpt masks (D1545, D1546).

use vc_diagnostics::Code;

use crate::CompileInput;
use crate::testing::file;

fn config(auth: &str) -> String {
    format!("syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\nauth:\n{auth}")
}

fn codes(auth: &str) -> Vec<(Code, String)> {
    let files = vec![file("vibranium.config.yaml", &config(auth))];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    let mut found: Vec<_> = compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect();
    found.sort();
    found
}

const EXCHANGE: &str = "  - id: swap\n    type: oauth2TokenExchange\n    tokenUrl: http://id/token\n";

#[test]
fn a_whole_exchange_digest_and_device_code_auth_is_clean() {
    let auth = format!(
        "{EXCHANGE}    subjectToken: '${{var.user}}'\n    subjectTokenType: jwt\n    actorToken: '${{var.gateway}}'\n    actorTokenType: urn:example:token\n    requestedTokenType: idToken\n    resource: [https://orders.example]\n    audience: orders\n  - id: legacy\n    type: digest\n    username: ada\n    password: '${{secret.ADA}}'\n    algorithm: SHA-256-sess\n    qop: auth-int\n  - id: tv\n    type: oauth2DeviceCode\n    deviceAuthorizationUrl: http://id/device\n    tokenUrl: http://id/token\n    clientId: tv\n    refreshToken: ''\n"
    );
    let with_vars = format!("{auth}vars: {{user: u, gateway: g}}\n");
    assert_eq!(codes(&with_vars), []);
}

#[test]
fn an_exchange_with_no_subject_is_v1005() {
    let message = "an `oauth2TokenExchange` auth needs `subjectToken` or `subjectAuth`".to_owned();
    assert_eq!(codes(EXCHANGE), [(Code::V1005, message)]);
}

#[test]
fn each_new_type_needs_its_keys() {
    let auth = "  - id: legacy\n    type: digest\n  - id: tv\n    type: oauth2DeviceCode\n";
    let needs = |kind: &str, key: &str| {
        (Code::V1005, format!("{} auth needs `{key}`", crate::shapes::article(&format!("`{kind}`"))))
    };
    let mut expected = vec![
        needs("digest", "username"),
        needs("digest", "password"),
        needs("oauth2DeviceCode", "deviceAuthorizationUrl"),
        needs("oauth2DeviceCode", "tokenUrl"),
        needs("oauth2DeviceCode", "clientId"),
    ];
    expected.sort();
    assert_eq!(codes(auth), expected);
}

#[test]
fn a_token_beside_the_auth_that_gives_it_is_v2214() {
    let auth = format!(
        "{EXCHANGE}    subjectToken: s\n    subjectAuth: login\n    actorToken: a\n    actorAuth: login\n  - id: login\n    type: bearer\n    token: t\n"
    );
    let found: Vec<_> = codes(&auth).into_iter().filter(|(code, _)| *code == Code::V2214).collect();
    let row = |token: &str, source: &str| (Code::V2214, format!("`{token}` and `{source}` exclude each other"));
    assert_eq!(found, [row("actorToken", "actorAuth"), row("subjectToken", "subjectAuth")]);
}

#[test]
fn an_actor_type_with_no_actor_is_v2211() {
    let auth = format!("{EXCHANGE}    subjectToken: s\n    actorTokenType: jwt\n");
    let message = "`actorTokenType` needs `actorToken` or `actorAuth`".to_owned();
    assert_eq!(codes(&auth), [(Code::V2211, message)]);
}

#[test]
fn a_token_type_that_is_no_short_name_or_uri_is_v2302_and_a_template_is_left_to_the_run() {
    let auth = format!(
        "{EXCHANGE}    subjectToken: s\n    subjectTokenType: access_token\n    requestedTokenType: '${{var.kind}}'\nvars: {{kind: jwt}}\n"
    );
    assert_eq!(codes(&auth), [(Code::V2302, "`access_token` is not a token type".to_owned())]);
}

#[test]
fn an_unknown_digest_algorithm_or_qop_is_v2302() {
    let auth = "  - id: legacy\n    type: digest\n    username: u\n    password: p\n    algorithm: SHA-1\n    qop: auth-conf\n";
    let found: Vec<Code> = codes(auth).into_iter().map(|(code, _)| code).collect();
    assert_eq!(found, [Code::V2302, Code::V2302]);
}

#[test]
fn refresh_keys_on_digest_are_v2213() {
    let auth = "  - id: legacy\n    type: digest\n    username: u\n    password: p\n    refreshOn: [401]\n";
    assert_eq!(codes(auth), [(Code::V2213, "`refreshOn` does not apply to a `digest` auth".to_owned())]);
}

#[test]
fn every_credential_written_as_text_is_masked_and_templates_are_not() {
    let root = vc_parser::parse(
        vc_model::SourceFileId::new(0),
        vc_parser::Syntax::Yaml,
        concat!(
            "auth:\n",
            "  - {type: basic, username: u, password: hunter2}\n",
            "  - {type: oauth2RefreshToken, refreshToken: r3fresh, clientSecret: '${secret.S}'}\n",
            "  - {type: oauth2TokenExchange, subjectToken: subj, actorToken: act}\n",
            "  - {type: digest, password: ''}\n",
        ),
    )
    .0
    .unwrap();
    let masked: Vec<(u32, &str)> = super::super::jwt::client_secrets(&root)
        .into_iter()
        .map(|entry| (entry.key_span.start.line, entry.key.as_str()))
        .collect();
    assert_eq!(masked, [(2, "password"), (3, "refreshToken"), (4, "subjectToken"), (4, "actorToken")]);
}
