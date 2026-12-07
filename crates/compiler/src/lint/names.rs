//! V4003 and V4004: file IDs, tags and profiles that break the naming conventions.

use vc_diagnostics::{Code, Diagnostic, Fix, TextEdit};
use vc_model::{FileKind, SourceSpan};
use vc_parser::Node;

use super::{Lint, LintCx, config_uses};
use crate::link::{self, Source};
use crate::naming;

/// V4003: a file ID word that is not lower case (`services/users/CRUD.test.yaml`), or a test
/// file named after its service instead of an area (`services/users/users.test.yaml`).
pub struct FileNames;

/// V4004: a tag that is not lower kebab-case, or a profile that is not camelCase (D886).
pub struct Labels;

impl Lint for FileNames {
    fn code(&self) -> Code {
        Code::V4003
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        cx.project.sources.iter().filter_map(|source| self.file(source)).collect()
    }
}

/// The first character of a file ID that is not a lowercase letter, digit, dash or dot; a capital is one.
fn bad_char(id: &str) -> Option<char> {
    id.chars().find(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.')))
}

impl FileNames {
    fn file(&self, source: &Source<'_>) -> Option<Diagnostic> {
        let id = source.id.as_deref()?;
        let spot = source.root.entries().first().map_or(source.root.span, |entry| entry.key_span);
        if naming::is_file_id(id) {
            return self.area(source, id, spot);
        }
        let message = bad_char(id).map_or_else(
            || format!("the file ID `{id}` is not made of lowercase kebab words"),
            |bad| format!("the file ID `{id}` has `{bad}`; file IDs are lowercase kebab words"),
        );
        let diagnostic = Diagnostic::new(self.code(), spot, message).label("in this file's path");
        let help = format!("move it with `vc rename {id} {}`, which updates every reference", naming::file_id(id));
        Some(diagnostic.help(help))
    }

    /// A test file whose area repeats its service: `users.users`.
    fn area(&self, source: &Source<'_>, id: &str, spot: SourceSpan) -> Option<Diagnostic> {
        let mut words = id.rsplit('.');
        let (area, service) = (words.next()?, words.next()?);
        if source.kind != FileKind::Test || area != service {
            return None;
        }
        let message = format!("the file ID `{id}` repeats the service name `{service}`");
        let diagnostic = Diagnostic::new(self.code(), spot, message).label("in this file's path");
        let help = format!("name the file after what its tests cover: `vc rename {id} {service}.crud`");
        Some(diagnostic.help(help))
    }
}

impl Lint for Labels {
    fn code(&self) -> Code {
        Code::V4004
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let tagged = cx.test_files().flat_map(|source| {
            let tests = link::list(source.root, "tests").iter();
            std::iter::once(source.root).chain(tests)
        });
        let tags = tagged.flat_map(|node| link::list(node, "tags").iter());
        let mut found: Vec<Diagnostic> = tags.filter_map(|tag| self.tag(tag, cx.project.config())).collect();
        if let Some(config) = cx.project.config() {
            let profiles = link::list(config.root, "profiles").iter();
            found.extend(profiles.filter_map(|profile| self.profile(profile.get("id")?)));
        }
        found
    }
}

impl Labels {
    fn tag(&self, node: &Node, config: Option<&Source<'_>>) -> Option<Diagnostic> {
        let written = node.as_str()?;
        if naming::is_tag(written) {
            return None;
        }
        let better = naming::tag(written);
        let message = format!("tag `{written}` is not lower kebab-case");
        let diagnostic = Diagnostic::new(self.code(), node.span, message).label("rename it");
        if !naming::is_tag(&better) || node.span.byte_range().len() != written.len() {
            return Some(diagnostic.help("tags are lower case, with a dash between words: `slow-network`"));
        }
        let diagnostic = diagnostic.help(format!("tags are lower case, with a dash between words: `{better}`"));
        let mut edits = vec![TextEdit::replace(node.span, better.clone())];
        edits.extend(config.map(|config| config_uses::tag_edits(config, written, &better)).unwrap_or_default());
        if !better.eq_ignore_ascii_case(written) {
            return Some(diagnostic.fix(Fix::suggested(format!("Rename `{written}` to `{better}`"), edits)));
        }
        Some(diagnostic.fix(Fix::certain(format!("Write `{better}`"), edits)))
    }

    fn profile(&self, node: &Node) -> Option<Diagnostic> {
        let written = node.as_str()?;
        if naming::is_camel_id(written) {
            return None;
        }
        let message = format!("profile `{written}` is not camelCase");
        let diagnostic = Diagnostic::new(self.code(), node.span, message).label("rename it");
        let better = naming::camel_id(written);
        Some(diagnostic.help(format!("profile IDs are camelCase: `{better}`, also where it is used")))
    }
}
