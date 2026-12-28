//! Scratch Pad secrets (D1688, D1704): values only in the keychain, names in `.env.schema`.

use std::fs;
use std::sync::Arc;

use vc_interfaces::{Keychain as _, SecretError};
use vc_model::SecretsConfig;
use vc_testkit::{
    FakeTransport, FakeVcs, MemoryCompileCache, MemoryEnvironment, MemoryKeychain, RecordingTransport, status,
};

use super::{ScratchSecret, SecretsRemoved, declares, is_secret_name, lifetime, partial, still_declared};
use crate::ports::SecretSource;
use crate::{AdhocCall, CallRequest, Engine, EngineBuilder, EngineError};

const SERVICE: &str = "io.github.v007m.vibranium.scratchpad";

fn pad(data: &std::path::Path, keychain: &Arc<MemoryKeychain>) -> (Engine, vc_testkit::Recordings) {
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::new(|_, _| Ok(status(200)))));
    let engine = EngineBuilder::scratchpad_at(data)
        .unwrap()
        .compile_cache(Arc::new(MemoryCompileCache::new()))
        .environment(Arc::new(MemoryEnvironment::new(&[])))
        .vcs(Arc::new(FakeVcs::default()))
        .keychain(keychain.clone())
        .transport(Arc::new(transport))
        .build()
        .unwrap();
    (engine, recordings)
}

fn secret(name: &str, stored: bool) -> ScratchSecret {
    ScratchSecret { name: name.to_owned(), stored }
}

#[test]
fn a_set_secret_is_in_the_keychain_and_declared_never_written_to_a_file() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    engine.set_scratchpad_secret("GITHUB_TOKEN", "ghp-first".into()).unwrap();
    engine.set_scratchpad_secret("GITHUB_TOKEN", "ghp-second".into()).unwrap();
    assert_eq!(keychain.get(SERVICE, "GITHUB_TOKEN").unwrap().unwrap().expose(), "ghp-second");
    let schema = fs::read_to_string(engine.root().join(".env.schema")).unwrap();
    assert_eq!(schema, "GITHUB_TOKEN=\n");
    assert_eq!(engine.scratchpad_secrets().unwrap(), [secret("GITHUB_TOKEN", true)]);
    for entry in walk(engine.root()) {
        assert!(!fs::read(&entry).unwrap().windows(10).any(|w| w == b"ghp-second"), "{}", entry.display());
    }
}

#[tokio::test]
async fn a_call_reads_the_secret_from_the_keychain() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, recordings) = pad(data.path(), &keychain);
    engine.set_scratchpad_secret("API_KEY", "k-31337".into()).unwrap();
    let headers = vec![("X-Key".to_owned(), "${secret.API_KEY}".to_owned())];
    let call =
        AdhocCall { method: "GET".into(), url: "http://127.0.0.1:4010/me".into(), headers, ..AdhocCall::default() };
    let outcome = engine.call(&CallRequest { adhoc: Some(call), ..CallRequest::default() }).await.unwrap();
    assert_eq!(outcome.exit, 0, "{outcome:?}");
    let sent = recordings.take();
    assert_eq!(sent[0].request.headers.get("x-key").and_then(|value| value.to_str().ok()), Some("k-31337"));
}

#[test]
fn removing_deletes_the_value_and_the_name_unless_a_saved_request_uses_it() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    for name in ["USED", "LOOSE"] {
        engine.set_scratchpad_secret(name, "v-1".into()).unwrap();
    }
    fs::create_dir_all(engine.root().join("services/gh")).unwrap();
    let api = "baseUrl: http://x\napis:\n  - id: me\n    path: /me\n    headers: {X-Key: '${secret.USED}'}\n";
    fs::write(engine.root().join("services/gh/gh.api.yaml"), api).unwrap();
    let removed = engine.remove_scratchpad_secrets(&["USED".into(), "LOOSE".into()]).unwrap();
    assert_eq!(removed, SecretsRemoved { removed: vec!["LOOSE".into()], kept: vec!["USED".into()] });
    assert!(keychain.get(SERVICE, "USED").unwrap().is_none() && keychain.get(SERVICE, "LOOSE").unwrap().is_none());
    assert_eq!(engine.scratchpad_secrets().unwrap(), [secret("USED", false)]);
}

#[test]
fn bad_names_blank_values_and_projects_are_refused() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    for (name, value) in [("1ABC", "v"), ("A-B", "v"), ("", "v"), ("OK", "  ")] {
        assert!(matches!(engine.set_scratchpad_secret(name, value.into()), Err(EngineError::Setting { .. })), "{name}");
    }
    let project = crate::sample::builder(FakeVcs::default()).keychain(keychain).build().unwrap();
    let refused = project.set_scratchpad_secret("OK", "v".into()).unwrap_err();
    assert!(matches!(refused, EngineError::Setting { ref reason, .. } if reason.contains("only the Scratch Pad")));
    assert!(project.scratchpad_secrets().is_err() && project.remove_scratchpad_secrets(&[]).is_err());
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() { found.extend(walk(&path)) } else { found.push(path) }
    }
    found
}

#[test]
fn a_value_lasts_for_the_login_session_on_linux_only() {
    let session =
        "on Linux the kernel keyring keeps a value for the login session only: after a restart, store it again";
    assert_eq!(lifetime("linux"), Some(session));
    assert_eq!((lifetime("macos"), lifetime("windows")), (None, None));
    let data = tempfile::tempdir().unwrap();
    let (engine, _) = pad(data.path(), &Arc::new(MemoryKeychain::new()));
    assert_eq!(engine.scratchpad_secrets_lifetime(), lifetime(std::env::consts::OS));
}

#[test]
fn a_broken_file_blocks_no_removal_and_still_keeps_the_names_it_reads() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    for name in ["USED", "LOOSE", "NOTED"] {
        engine.set_scratchpad_secret(name, "v-1".into()).unwrap();
    }
    for dir in ["gh", "ops"] {
        fs::create_dir_all(engine.root().join(format!("services/{dir}"))).unwrap();
    }
    let broken = "baseUrl: http://x\napis:\n  - id: me\n    headers: {X-Key: '${secret.USED}'\n  - [\n";
    fs::write(engine.root().join("services/gh/gh.api.yaml"), broken).unwrap();
    let noted = "# reads ${secret.NOTED} once it is set\nbaseUrl: http://x\napis:\n  - id: ping\n    path: /ping\n";
    fs::write(engine.root().join("services/ops/ops.api.yaml"), noted).unwrap();
    let removed = engine.remove_scratchpad_secrets(&["USED".into(), "LOOSE".into(), "NOTED".into()]).unwrap();
    let want = SecretsRemoved { removed: vec!["LOOSE".into(), "NOTED".into()], kept: vec!["USED".into()] };
    assert_eq!(removed, want, "a comment reads nothing; a file that does not parse is read as text");
    assert_eq!(engine.scratchpad_secrets().unwrap(), [secret("USED", false)]);
}

#[test]
fn a_refusal_to_undeclare_says_the_value_is_gone_and_why_the_name_stays() {
    let refused = EngineError::Edit { reason: "nothing was written: x".into(), help: Some("run `vc check`".into()) };
    let said = still_declared("GITHUB_TOKEN", refused);
    let reason = "removed the value of GITHUB_TOKEN, but its name stays in .env.schema: nothing was written: x";
    assert!(
        matches!(&said, EngineError::Edit { reason: given, help: Some(help) } if given == reason && help == "run `vc check`"),
        "{said:?}"
    );
    let other = still_declared("A", EngineError::NoFilesMatch { path: "x".into() });
    assert!(matches!(other, EngineError::NoFilesMatch { .. }), "{other:?}");
}

#[tokio::test]
async fn only_the_scratch_pad_has_the_keychain_provider() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    keychain.set(SERVICE, "API_KEY", &vc_interfaces::Secret::new("k-pad")).unwrap();
    let (engine, _) = pad(data.path(), &keychain);
    let config =
        SecretsConfig { provider: "keychain".into(), declared: vec!["API_KEY".into()], ..SecretsConfig::default() };
    let environment: Arc<dyn vc_interfaces::Environment> = Arc::new(MemoryEnvironment::new(&[]));
    let source = SecretSource { config: &config, environment: &environment, profile: None };
    assert!(engine.secret_providers(&source).get("keychain").is_ok());
    let project = crate::sample::builder(FakeVcs::default()).keychain(keychain).build().unwrap();
    let unknown = SecretError::Unknown { provider: "keychain".into() };
    assert_eq!(project.secret_providers(&source).get("keychain").err(), Some(unknown));
    assert!(
        project.secret_providers(&source).get("env").is_ok()
            && project.secret_providers(&source).get("varlock").is_ok()
    );
    let refused = project.loaded_secrets(&source).await.unwrap_err();
    let want = EngineError::Setting {
        origin: "secrets".into(),
        reason: "unknown secrets provider `keychain`".into(),
        help: None,
    };
    assert_eq!(refused, want, "a project never reads the Scratch Pad's keychain");
}

#[test]
fn a_project_config_naming_the_keychain_provider_is_refused() {
    let files: [(&str, &[u8]); 1] = [("vibranium.config.yaml", b"syntaxVersion: 2\nsecrets: {provider: keychain}\n")];
    let project = crate::sample::builder(FakeVcs::default())
        .sources(Arc::new(vc_testkit::MemorySources::new(&files)))
        .keychain(Arc::new(MemoryKeychain::new()))
        .build()
        .unwrap();
    let report = project.check(&crate::CheckRequest::default()).unwrap();
    let found: Vec<(String, String)> =
        report.diagnostics.iter().map(|found| (found.code.to_string(), found.message.clone())).collect();
    assert_eq!(found, [("V2302".to_owned(), "expected one of `env`, `varlock`, found `keychain`".to_owned())]);
}

#[test]
fn a_secret_whose_name_cannot_be_declared_is_never_stored() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    let schema = engine.root().join(".env.schema");
    fs::write(&schema, "").unwrap();
    let mut permissions = fs::metadata(&schema).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&schema, permissions.clone()).unwrap();
    let refused = engine.set_scratchpad_secret("API_KEY", "k-never".into());
    #[expect(clippy::permissions_set_readonly_false, reason = "gives the temporary folder back to be removed")]
    permissions.set_readonly(false);
    fs::set_permissions(&schema, permissions).unwrap();
    assert!(matches!(&refused, Err(EngineError::Sources { reason }) if reason.contains(".env.schema")), "{refused:?}");
    assert!(keychain.get(SERVICE, "API_KEY").unwrap().is_none(), "the value is not kept when its name is not");
    assert_eq!(fs::read_to_string(&schema).unwrap(), "");
}

#[test]
fn a_bad_name_anywhere_in_a_removal_deletes_nothing() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    engine.set_scratchpad_secret("GITHUB_TOKEN", "ghp-kept".into()).unwrap();
    let refused = engine.remove_scratchpad_secrets(&["GITHUB_TOKEN".into(), "bad name".into()]).unwrap_err();
    let want = EngineError::Setting {
        origin: "Scratch Pad".into(),
        reason: "`bad name` is not a secret name".into(),
        help: Some("use letters, digits and `_`, such as GITHUB_TOKEN".into()),
    };
    assert_eq!(refused, want);
    assert_eq!(keychain.get(SERVICE, "GITHUB_TOKEN").unwrap().unwrap().expose(), "ghp-kept");
    assert_eq!(fs::read_to_string(engine.root().join(".env.schema")).unwrap(), "GITHUB_TOKEN=\n");
}

#[test]
fn an_export_declaration_is_removed_with_its_value() {
    let (data, keychain) = (tempfile::tempdir().unwrap(), Arc::new(MemoryKeychain::new()));
    let (engine, _) = pad(data.path(), &keychain);
    fs::write(engine.root().join(".env.schema"), "# @optional\nexport API_KEY=\nKEEP=\n").unwrap();
    engine.set_scratchpad_secret("API_KEY", "k-1".into()).unwrap();
    let removed = engine.remove_scratchpad_secrets(&["API_KEY".into()]).unwrap();
    assert_eq!(removed, SecretsRemoved { removed: vec!["API_KEY".into()], kept: Vec::new() });
    assert_eq!(fs::read_to_string(engine.root().join(".env.schema")).unwrap(), "# @optional\nKEEP=\n");
    assert_eq!(engine.scratchpad_secrets().unwrap(), [secret("KEEP", false)]);
}

#[test]
fn a_line_declares_a_name_as_the_schema_reads_it() {
    let lines = [("A=\n", true), ("  export A=x\n", true), ("A = 1", true), ("# A=\n", false), ("AB=\n", false)];
    for (line, want) in lines {
        assert_eq!(declares(line, "A"), want, "{line:?}");
    }
    assert!(!declares("exportA=\n", "A") && declares("exportA=\n", "exportA"));
}

#[test]
fn an_error_part_way_through_a_removal_names_the_values_already_gone() {
    let done = SecretsRemoved { removed: vec!["A".into()], kept: vec!["B".into()] };
    let edit = partial(&done, EngineError::Edit { reason: "x".into(), help: Some("h".into()) });
    assert_eq!(
        edit,
        EngineError::Edit { reason: "removed the values of A, B first; then x".into(), help: Some("h".into()) }
    );
    let keychain = partial(&done, super::keychain_error(&vc_interfaces::KeychainError::new("locked")));
    let want = EngineError::Setting {
        origin: "Scratch Pad".into(),
        reason: "removed the values of A, B first; then the OS keychain: the keychain is unavailable: locked".into(),
        help: Some("unlock the keychain and try again".into()),
    };
    assert_eq!(keychain, want);
    let none = partial(&SecretsRemoved::default(), EngineError::Edit { reason: "x".into(), help: None });
    assert_eq!(none, EngineError::Edit { reason: "x".into(), help: None });
    let other = partial(&done, EngineError::NoFilesMatch { path: "p".into() });
    assert_eq!(other, EngineError::NoFilesMatch { path: "p".into() });
}

#[test]
fn a_secret_name_is_a_letter_or_underscore_then_letters_digits_and_underscores_up_to_128() {
    for good in ["A", "_", "_A1", "GITHUB_TOKEN", "shop_token", &"A".repeat(128)] {
        assert!(is_secret_name(good), "{good}");
    }
    for bad in ["", "1A", "A-B", "A B", "A=1", "A\nB", "É", &"A".repeat(129)] {
        assert!(!is_secret_name(bad), "{bad}");
    }
}
