//! `source.openapi` paths: from the api file's folder; the project root's file under a bare path is
//! V1019 with a rooted fix, a missing one V2004 stating the rule (D875, D936).

use std::collections::BTreeSet;

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{ContentHash, SourceFile, SourcePath};

use crate::CompileInput;

const CONFIG: &str = "syntaxVersion: 2\nproject: shop\nprofiles:\n  - id: dev\n    default: true\n";

fn file(path: &str, text: &str) -> SourceFile {
    SourceFile { path: SourcePath::new(path).unwrap(), text: text.to_owned(), hash: ContentHash::new([0; 32]) }
}

/// The diagnostics of an api file `services/users/users.api.yaml` whose `source.openapi` is
/// `openapi`, with `listed` as the project's other files.
fn compiled(openapi: &str, listed: &[&str]) -> Vec<Diagnostic> {
    let apis = format!("baseUrl: http://x\nsource:\n  openapi: {openapi}\napis:\n  - id: get\n    path: /a\n");
    let files = vec![file("vibranium.config.yaml", CONFIG), file("services/users/users.api.yaml", &apis)];
    let assets: BTreeSet<SourcePath> = listed.iter().map(|path| SourcePath::new(path).unwrap()).collect();
    let compiled = crate::compile(CompileInput { files, assets: Some(assets), ..CompileInput::default() });
    compiled.diagnostics.iter().cloned().collect()
}

#[test]
fn a_bare_openapi_path_beside_the_api_file_is_clean() {
    assert_eq!(compiled("local.yaml", &["services/users/local.yaml"]).len(), 0);
    assert_eq!(compiled("/specs/u.yaml", &["specs/u.yaml"]).len(), 0);
}

#[test]
fn a_bare_openapi_path_found_only_at_the_root_is_v1019_with_a_rooted_fix() {
    let found = compiled("specs/u.yaml", &["specs/u.yaml"]);
    let [old] = &found[..] else { panic!("{found:?}") };
    assert_eq!(old.code, Code::V1019);
    let [fix] = &old.fixes[..] else { panic!("{old:?}") };
    assert!(fix.certain);
    assert_eq!(fix.edits[0].new_text, "/specs/u.yaml");
}

#[test]
fn a_missing_openapi_path_is_v2004_naming_the_file_rule() {
    let found = compiled("nowhere.yaml", &["specs/u.yaml"]);
    let [missing] = &found[..] else { panic!("{found:?}") };
    assert_eq!(missing.code, Code::V2004);
    assert!(
        missing.help[0].contains("relative to the file that holds them, here services/users"),
        "{:?}",
        missing.help
    );
}
