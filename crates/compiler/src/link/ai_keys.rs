//! The `ai` block's keys (D1173), checked where they are written. A file's block on a file
//! whose type reads none, and `paths` beside a format other than `custom` (a plugin's included,
//! D1431), are V2213 with a fix that removes them; `custom` or a plugin's format on an `sse` api,
//! which streams, is V2213 too. An api that reads a
//! block with no `format` is V1005, `custom` without `paths` is V2211, and `ai: true` is V2302.

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{AiFormatName, FileKind, Protocol};
use vc_parser::{Entry, Node, ScalarKind};

use super::build;
use super::project::{self, Project, Source};
use super::protocol_keys::remove_fix;
use crate::{shape_check, shapes};

/// Every api file's block and every api's.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let mut found = Vec::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Api) {
        found.extend(file_block(project, source));
        for api in project::list(source.root, "apis") {
            found.extend(api_block(project, source, api));
        }
    }
    let mut diagnostics = Diagnostics::new();
    for diagnostic in found {
        let seen =
            diagnostics.iter().any(|old| old.code == diagnostic.code && old.primary.span == diagnostic.primary.span);
        if !seen {
            diagnostics.push(diagnostic);
        }
    }
    diagnostics
}

/// V2213 at a file's block whose type reads none, else at its `paths` beside another format.
fn file_block(project: &Project<'_>, source: &Source<'_>) -> Option<Diagnostic> {
    let root = source.root;
    let entry = root.entry("ai")?;
    let file = project.protocol(root, root);
    if !build::takes_ai(file) {
        return Some(stray_file_block(source, entry, file));
    }
    let format = entry.value.entry("format")?;
    stray_paths(project, (source, &entry.value), format)
}

fn stray_file_block(source: &Source<'_>, entry: &Entry, file: Protocol) -> Diagnostic {
    let kind = file.named();
    let diagnostic = Diagnostic::new(Code::V2213, entry.key_span, format!("`ai` does not apply to {kind} file"))
        .label(format!("not {kind} file key"))
        .help("remove `ai`; only an `http` or `sse` api reads a model's answer, so write it on such an api");
    remove_fix(diagnostic, source, entry)
}

/// The checks of the blocks an api reads: its own over its file's.
fn api_block(project: &Project<'_>, source: &Source<'_>, api: &Node) -> Vec<Diagnostic> {
    let own = api.entry("ai");
    if let Some(entry) = own.filter(|entry| entry.value.as_scalar().is_some()) {
        return not_false(entry).into_iter().collect();
    }
    let Some(blocks) = build::ai_blocks(project, source, api) else { return Vec::new() };
    let Some(written) = own.or_else(|| blocks[1].and_then(|_| source.root.entry("ai"))) else { return Vec::new() };
    let Some(format) = blocks.iter().flatten().find_map(|block| block.entry("format")) else {
        return vec![shape_check::missing_key(&written.value, shapes::ai(), ("format", Some("an `ai` block")))];
    };
    let mut found: Vec<Diagnostic> =
        blocks[0].and_then(|block| stray_paths(project, (source, block), format)).into_iter().collect();
    let sse = project.protocol(source.root, api) == Protocol::Sse;
    if let Some(name) = format.value.as_str().filter(|name| sse && project.plugin_formats.contains_key(*name)) {
        found.push(streamed(api, format, (name, "plugin formats read whole bodies")));
        return found;
    }
    if format.value.as_str() != Some(AiFormatName::Custom.key()) {
        return found;
    }
    if sse {
        found.push(streamed(api, format, (AiFormatName::Custom.key(), "reads whole bodies only")));
    } else if !blocks.iter().flatten().any(|block| block.get("paths").is_some()) {
        found.push(no_paths(format));
    }
    found
}

/// V2302 at `ai: true`: the block is a map, and `false` the only other value.
fn not_false(entry: &Entry) -> Option<Diagnostic> {
    let scalar = entry.value.as_scalar()?;
    if scalar.kind == ScalarKind::Bool && scalar.text.eq_ignore_ascii_case("false") {
        return None;
    }
    let message = "`ai` takes a block, or `false` to read no answer".to_owned();
    Some(
        Diagnostic::new(Code::V2302, entry.value.span, message)
            .label("not a block")
            .help("write `ai: {format: openai-chat}`, or `ai: false` to turn the file's block off for this api"),
    )
}

/// V2213 with a removing fix at `block`'s `paths` when `format` is a known one but `custom`, a
/// plugin's included.
fn stray_paths(project: &Project<'_>, (source, block): (&Source<'_>, &Node), format: &Entry) -> Option<Diagnostic> {
    let paths = block.entry("paths")?;
    let name = format.value.as_str().filter(|name| *name != AiFormatName::Custom.key())?;
    let known = AiFormatName::from_key(name).is_some() || project.plugin_formats.contains_key(name);
    known.then_some(())?;
    let message = format!("`paths` does not apply to `format: {name}`");
    let diagnostic = Diagnostic::new(Code::V2213, paths.key_span, message)
        .label("read only with `format: custom`")
        .secondary(format.value.span, "the format that reads the answer")
        .help(format!("remove `paths`; `{name}` knows where its answer sits"));
    Some(remove_fix(diagnostic, source, paths))
}

/// V2213 at `custom`, or a plugin's format, read by an `sse` api: it reads whole bodies only.
fn streamed(api: &Node, format: &Entry, (name, label): (&str, &str)) -> Diagnostic {
    let message = format!("`format: {name}` does not apply to an `sse` api");
    let diagnostic = Diagnostic::new(Code::V2213, format.value.span, message)
        .label(label)
        .help("read the stream with a provider's format, such as `openai-chat`, or make the api `http`");
    match api.entry("type") {
        Some(typed) => diagnostic.secondary(typed.value.span, "an `sse` api"),
        None => diagnostic,
    }
}

/// V2211 at `custom` with no `paths` in either block.
fn no_paths(format: &Entry) -> Diagnostic {
    Diagnostic::new(Code::V2211, format.key_span, "`format: custom` needs `paths.text`".to_owned())
        .label("`paths` is missing")
        .help("add `paths: {text: answer}`: where the body holds the answer's text, as a `body.match` path")
}

#[cfg(test)]
#[path = "ai_keys_tests.rs"]
mod tests;
