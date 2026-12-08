//! What the shapes' migration tests share: a file read through the migration pass, and the file
//! its V1019 fixes write.

use vc_diagnostics::{Code, Diagnostics, TextEdit};
use vc_model::{FileKind, SourceFileId};
use vc_parser::{Document, Node, Syntax};

use crate::{migrate, shape_check, shapes};

/// `text`, a file of `kind`, after the migration pass, with the V1019s it reported.
pub fn migrated(kind: FileKind, text: &str) -> (Node, Diagnostics) {
    migrated_as(Syntax::Yaml, kind, text)
}

/// [`migrated`] for a file in `syntax`.
pub fn migrated_as(syntax: Syntax, kind: FileKind, text: &str) -> (Node, Diagnostics) {
    let (root, _) = vc_parser::parse(SourceFileId::new(0), syntax, text);
    let mut root = root.unwrap();
    let found = migrate::run(&mut root, shapes::root(kind), (text, syntax));
    (root, found)
}

/// `text` with every fix applied (two fixes that are one change, as a merge of siblings makes, apply once), and what is left to report afterwards.
pub fn fixed(kind: FileKind, text: &str) -> (String, Vec<Code>) {
    let (_, found) = migrated(kind, text);
    assert!(found.iter().all(|d| d.code == Code::V1019 && d.fixes.first().is_some_and(|fix| fix.certain)), "{found:?}");
    let mut edits: Vec<TextEdit> = Vec::new();
    for edit in found.iter().flat_map(|d| d.fixes[0].edits.clone()) {
        if !edits.contains(&edit) {
            edits.push(edit);
        }
    }
    let document = Document::parse(SourceFileId::new(0), Syntax::Yaml, text).unwrap();
    let text = document.apply(&edits).unwrap().text().to_owned();
    let (root, again) = migrated(kind, &text);
    let walk = shape_check::check(&root, shapes::root(kind));
    let left = again.iter().map(|d| d.code).chain(walk.diagnostics.iter().map(|d| d.code));
    (text, left.collect())
}
