//! `refreshBefore` and `refreshOn` on the auth types that never fetch again are V2213 (D938).

use vc_diagnostics::Code;
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

fn config(auth: &str) -> String {
    format!("syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\nauth:\n{auth}")
}

fn codes(auth: &str) -> Vec<(Code, String)> {
    let text = config(auth);
    let path = SourcePath::new("vibranium.config.yaml").unwrap();
    let files = vec![SourceFile { path, text, hash: ContentHash::new([0; 32]) }];
    let compiled = crate::compile(CompileInput { files, ..CompileInput::default() });
    compiled.diagnostics.iter().map(|found| (found.code, found.message.clone())).collect()
}

#[test]
fn refresh_on_on_basic_is_v2213() {
    let auth =
        "  - id: web\n    type: basic\n    username: u\n    password: p\n    refreshOn: [401]\n    refreshBefore: 1m\n";
    let mut found = codes(auth);
    found.sort();
    let row = |key: &str| (Code::V2213, format!("`{key}` does not apply to a `basic` auth"));
    assert_eq!(found, [row("refreshBefore"), row("refreshOn")]);
}

#[test]
fn refresh_before_on_oauth2_client_credentials_is_clean() {
    let auth = "  - id: shop\n    type: oauth2ClientCredentials\n    tokenUrl: http://id/token\n    clientId: c\n    clientSecret: s\n    refreshBefore: 30s\n    refreshOn: [401, 4xx]\n";
    assert_eq!(codes(auth), []);
}

#[test]
fn refresh_keys_on_a_plugin_are_accepted() {
    let auth = "  - id: custom\n    type: plugin\n    plugin: signer\n    refreshOn: [401]\n";
    assert!(!codes(auth).iter().any(|(code, _)| *code == Code::V2213));
}
