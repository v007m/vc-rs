//! Token sources: an unknown auth (V2002), one that gives no token (V2329), and loops (V2330),
//! and what the program holds for each source (D1544, D1547).

use vc_diagnostics::Code;
use vc_model::{AuthRef, ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

fn compiled(auth: &str) -> crate::Compiled {
    let text = format!(
        "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\nvars: {{user: ada}}\nauth:\n{auth}"
    );
    let path = SourcePath::new("vibranium.config.yaml").unwrap();
    let files = vec![SourceFile { path, text, hash: ContentHash::new([0; 32]) }];
    crate::compile(CompileInput { files, ..CompileInput::default() })
}

fn codes(auth: &str) -> Vec<(Code, String)> {
    let mut found: Vec<_> =
        compiled(auth).diagnostics.iter().map(|found| (found.code, found.message.clone())).collect();
    found.sort();
    found
}

/// An exchange `id` whose subject comes from `subject`, written as YAML.
fn exchange(id: &str, subject: &str) -> String {
    format!("  - id: {id}\n    type: oauth2TokenExchange\n    tokenUrl: http://id/token\n    subjectAuth: {subject}\n")
}

const LOGIN: &str = "  - id: login\n    type: oauth2Password\n    tokenUrl: http://id/token\n    clientId: c\n    username: '${var.user}'\n    password: '${secret.P}'\n";

#[test]
fn a_source_with_vars_builds_into_the_program() {
    let auth = format!("{}{LOGIN}", exchange("swap", "{use: login, vars: {user: grace}}"));
    let compiled = compiled(&format!("{auth}  - id: gate\n    type: bearer\n    token: t\n"));
    assert_eq!(compiled.diagnostics.iter().filter(|found| found.is_error()).count(), 0, "{:?}", compiled.diagnostics);
    let program = compiled.program.unwrap();
    let swap = program.auth.values().find(|def| def.kind == "oauth2TokenExchange").unwrap();
    let Some(AuthRef::Use { id, vars }) = swap.token_from.get("subjectToken") else { panic!("{:?}", swap.token_from) };
    assert_eq!(program.str(id.sym()), Some("login"));
    assert_eq!(vars.values.len(), 1);
    assert!(!swap.settings.contains_key("subjectAuth"), "a source is not a setting");
}

#[test]
fn an_unknown_source_is_v2002() {
    let found = codes(&exchange("swap", "nobody"));
    assert!(found.iter().any(|(code, message)| *code == Code::V2002 && message.contains("nobody")), "{found:?}");
}

#[test]
fn a_source_that_gives_no_token_is_v2329() {
    let web = "  - id: web\n    type: basic\n    username: u\n    password: p\n";
    let auth = format!("{}{web}{}", exchange("swap", "web"), exchange("off", "none"));
    let found: Vec<_> = codes(&auth).into_iter().filter(|(code, _)| *code == Code::V2329).collect();
    assert_eq!(
        found,
        [
            (Code::V2329, "`subjectAuth` names a `basic` auth, which gives no token".to_owned()),
            (Code::V2329, "`subjectAuth` names no auth, which gives no token".to_owned()),
        ]
    );
}

#[test]
fn a_self_loop_and_a_three_cycle_are_v2330_once_each() {
    let auth = format!("{}{}{}{}", exchange("me", "me"), exchange("a", "b"), exchange("b", "c"), exchange("c", "a"));
    let found: Vec<_> = codes(&auth).into_iter().filter(|(code, _)| *code == Code::V2330).collect();
    let row = |chain: &str| (Code::V2330, format!("auths take tokens from each other in a loop: {chain}"));
    assert_eq!(found, [row("a → b → c → a"), row("me → me")]);
}

#[test]
fn an_actor_loop_counts_too_and_a_chain_is_clean() {
    let loops = |auth: &str| codes(auth).into_iter().filter(|(code, _)| *code == Code::V2330).count();
    let chain = format!("{LOGIN}{}{}    actorAuth: a\n", exchange("a", "login"), exchange("b", "a"));
    assert_eq!(loops(&chain), 0);
    let looped = format!("{LOGIN}{}    actorAuth: a\n", exchange("a", "login"));
    assert_eq!(loops(&looped), 1);
}
