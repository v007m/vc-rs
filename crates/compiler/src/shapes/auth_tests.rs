//! The old spellings of the auth, path and certificate keys (D853, D874, D875, D883, D884):
//! each is read as the new one, reported as V1019, and the fix gives a file with none.

use vc_diagnostics::{Code, Diagnostics, TextEdit};
use vc_model::{FileKind, SourceFileId};
use vc_parser::{Document, Syntax};

use crate::{migrate, shape_check, shapes};

fn migrated(kind: FileKind, text: &str) -> (vc_parser::Node, Diagnostics) {
    let (root, _) = vc_parser::parse(SourceFileId::new(0), Syntax::Yaml, text);
    let mut root = root.unwrap();
    let found = migrate::run(&mut root, shapes::root(kind), (text, Syntax::Yaml));
    (root, found)
}

/// `text` with every fix applied, and what is left to report afterwards: the shape check's
/// diagnostics and any V1019.
fn fixed(kind: FileKind, text: &str) -> (String, Vec<Code>) {
    let (_, found) = migrated(kind, text);
    assert!(found.iter().all(|d| d.code == Code::V1019 && d.fixes.first().is_some_and(|fix| fix.certain)), "{found:?}");
    let edits: Vec<TextEdit> = found.iter().flat_map(|d| d.fixes[0].edits.clone()).collect();
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, text).unwrap();
    let text = document.apply(&edits).unwrap().text().to_owned();
    let (root, again) = migrated(kind, &text);
    let walk = shape_check::check(&root, shapes::root(kind));
    let left = walk.diagnostics.iter().map(|d| d.code);
    (text, again.iter().map(|d| d.code).chain(left).collect())
}

const OLD_AUTH: &str = "syntaxVersion: 2\nauth:\n  - id: login\n    type: flow\n    cache: true\n    steps:\n      - url: http://id/login\n  - id: web\n    type: oauth2AuthorizationCode\n    authorizeUrl: http://id/authorize\n    tokenUrl: http://id/token\n    clientId: cli\n  - id: again\n    type: oauth2Refresh\n    tokenUrl: http://id/token\n    clientId: cli\n    refreshToken: ${secret.R}\n  - id: aws\n    type: awsSigV4\n    payload: unsigned\n";

#[test]
fn the_old_auth_keys_are_v1019_with_certain_fixes_and_migrate_in_the_tree() {
    let (root, found) = migrated(FileKind::Config, OLD_AUTH);
    let messages: Vec<&str> = found.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(found.iter().filter(|d| d.code == Code::V1019).count(), 5, "{messages:?}");
    let auth = |index: usize| root.get("auth").unwrap().items()[index].clone();
    assert!(auth(0).get("requests").is_some() && auth(0).get("steps").is_none() && auth(0).get("cache").is_none());
    assert!(auth(1).get("authorizationUrl").is_some() && auth(1).get("authorizeUrl").is_none());
    assert_eq!(auth(2).get("type").and_then(|kind| kind.as_str()), Some("oauth2RefreshToken"));
    assert!(auth(3).get("payloadSigning").is_some() && auth(3).get("payload").is_none());
}

#[test]
fn applying_the_fixes_leaves_a_file_with_the_new_spellings_and_nothing_to_report() {
    let (text, left) = fixed(FileKind::Config, OLD_AUTH);
    assert!(left.is_empty(), "{left:?}\n{text}");
    for old in ["steps:", "cache:", "authorizeUrl", "oauth2Refresh\n", "payload:"] {
        assert!(!text.contains(old), "{old}\n{text}");
    }
    for new in ["requests:", "authorizationUrl:", "type: oauth2RefreshToken", "payloadSigning: unsigned"] {
        assert!(text.contains(new), "{new}\n{text}");
    }
}

#[test]
fn the_new_auth_spellings_report_nothing() {
    let text = "syntaxVersion: 2\nauth:\n  - id: login\n    type: flow\n    refreshOn: [401, 4xx]\n    requests:\n      - url: http://id/login\n  - id: again\n    type: oauth2RefreshToken\n    payloadSigning: signed\n";
    let (root, found) = migrated(FileKind::Config, text);
    assert!(found.is_empty(), "{found:?}");
    let left: Vec<_> =
        shape_check::check(&root, shapes::root(FileKind::Config)).diagnostics.iter().map(|d| d.code).collect();
    assert!(!left.contains(&Code::V1004) && !left.contains(&Code::V2302), "{left:?}");
}

#[test]
fn source_openapi_paths_gain_the_root_slash_but_urls_and_rooted_paths_stay() {
    let old = "source:\n  openapi: specs/users.yaml\napis: []\n";
    let (text, left) = fixed(FileKind::Api, old);
    assert_eq!(text, "source:\n  openapi: /specs/users.yaml\napis: []\n");
    assert!(left.is_empty(), "{left:?}");
    for same in ["https://x.test/spec.yaml", "/specs/users.yaml", "${var.spec}", "../../specs/users.yaml"] {
        let (_, found) = migrated(FileKind::Api, &format!("source:\n  openapi: {same}\napis: []\n"));
        assert!(found.is_empty(), "{same}");
    }
}

const OLD_TLS: &str = "syntaxVersion: 2\nhttp:\n  tls:\n    ca: certs/ca.pem\n    clients:\n      - id: partner\n        cert: certs/partner.crt\n        key: certs/partner.key\n      - id: inline\n        cert: \"-----BEGIN CERTIFICATE-----\\nMIIB\\n-----END CERTIFICATE-----\"\n        key: ${secret.INLINE_KEY}\n      - id: bundle\n        pkcs12: certs/a.p12\n";

#[test]
fn a_certificate_path_becomes_a_file_ref_and_pem_text_and_templates_stay() {
    let (text, left) = fixed(FileKind::Config, OLD_TLS);
    assert!(left.is_empty(), "{left:?}\n{text}");
    assert!(text.contains("ca: {$file: certs/ca.pem}"), "{text}");
    assert!(text.contains("cert: {$file: certs/partner.crt}"), "{text}");
    assert!(text.contains("key: {$file: certs/partner.key}"), "{text}");
    assert!(text.contains("key: ${secret.INLINE_KEY}") && text.contains("BEGIN CERTIFICATE"), "{text}");
    assert!(text.contains("pkcs12: certs/a.p12"), "{text}");
}

#[test]
fn a_list_of_cas_rewrites_only_its_paths() {
    let old = "syntaxVersion: 2\nhttp:\n  tls:\n    ca: [certs/a.pem, \"-----BEGIN CERTIFICATE-----\\nMIIB\"]\n";
    let (text, left) = fixed(FileKind::Config, old);
    assert!(left.is_empty(), "{left:?}");
    assert!(text.contains("ca: [{$file: certs/a.pem}, \"-----BEGIN CERTIFICATE-----\\nMIIB\"]"), "{text}");
    let again = "syntaxVersion: 2\nhttp:\n  tls:\n    ca: [{$file: certs/a.pem}]\n";
    assert!(migrated(FileKind::Config, again).1.is_empty());
}

#[test]
fn a_dropped_cache_key_says_why_so_the_fix_is_not_silent() {
    let (_, found) = migrated(FileKind::Config, OLD_AUTH);
    let dropped = found.iter().find(|d| d.message.contains("`cache`")).expect("the cache key is reported");
    let help = dropped.help.join(" ");
    assert!(help.contains("D874") && help.contains("always cached"), "{help}");
    assert!(dropped.fixes[0].title.contains("Remove `cache`"), "{:?}", dropped.fixes);
}
