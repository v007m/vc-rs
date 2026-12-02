//! The ID tables: duplicates (V2001), reserved IDs (V2006), including a client certificate
//! named `none`, and the file `id:` key (V2007, V1019).

use std::collections::HashMap;
use std::path::Path;

use vc_diagnostics::{Code, Diagnostic, Diagnostics, Fix, TextEdit};
use vc_model::{FileKind, SourceSpan};
use vc_parser::Node;

use super::build::NO_CLIENT_CERT;
use super::project;
use super::project::{Project, Source, whole_lines};
use super::refs::REPORT_FORMATS;

/// The root names no `id` may take (D128, D137).
const RESERVED: [&str; 11] =
    ["var", "env", "secret", "response", "request", "example", "item", "iteration", "fake", "dataset", "run"];

/// The config's top-level lists whose items have IDs.
const CONFIG_ITEMS: [&str; 5] = ["profiles", "auth", "generators", "plugins", "schedules"];

/// The items of the config `root`'s lists below the top level that have IDs: `datasets.files`
/// and `http.tls.clients`.
fn nested(root: &Node) -> impl Iterator<Item = &Node> {
    let files = root.get("datasets").map(|datasets| project::list(datasets, "files")).unwrap_or_default();
    files.iter().chain(project::tls_clients(root))
}

/// Every `id` value node a file declares, in file order.
pub fn declared<'a>(source: &Source<'a>) -> Vec<&'a Node> {
    let items: &[&str] = match source.kind {
        FileKind::Api => &["apis"],
        FileKind::Test => &["tests"],
        FileKind::Config => &CONFIG_ITEMS,
        FileKind::Load => &[],
    };
    let config = (source.kind == FileKind::Config).then_some(source.root);
    let nested = config.into_iter().flat_map(nested);
    let nodes = items.iter().flat_map(|key| project::list(source.root, key)).chain(nested);
    let nodes = nodes.chain(project::actions(source));
    let mut ids: Vec<&Node> = nodes.filter_map(|node| node.get("id")).collect();
    ids.sort_by_key(|node| node.span.start.offset);
    ids
}

/// Checks every file's IDs and the file IDs.
pub fn check(project: &Project<'_>, diagnostics: &mut Diagnostics) {
    for source in &project.sources {
        within_file(source, diagnostics);
        diagnostics.extend(explicit_id(source));
    }
    let clients = project.config().map(|config| project::tls_clients(config.root)).unwrap_or_default();
    diagnostics.extend(clients.iter().filter_map(no_cert_id));
    let plugins = project.config().map(|config| project::list(config.root, "plugins")).unwrap_or_default();
    diagnostics.extend(plugins.iter().filter_map(|plugin| format_id(plugin.get("id")?)));
    diagnostics.extend(second_config(project));
    let mut seen: HashMap<&str, SourceSpan> = HashMap::new();
    for source in &project.sources {
        let Some(id) = source.id.as_deref() else { continue };
        let spot = file_spot(source);
        if let Some(first) = seen.get(id) {
            let message = format!("two files have the ID `{id}`");
            let diagnostic = Diagnostic::new(Code::V2001, spot, message).label("this file's ID");
            let diagnostic = diagnostic.secondary(*first, "the other file with that ID");
            diagnostics.push(diagnostic.help("rename or move one of the files"));
        } else {
            seen.insert(id, spot);
        }
    }
}

/// V2001 for a second root config, such as a `vibranium.config.json` beside the `.yaml` one.
fn second_config(project: &Project<'_>) -> Option<Diagnostic> {
    let mut configs = project.sources.iter().filter(|source| source.kind == FileKind::Config);
    let first = file_spot(configs.next()?);
    let second = configs.next()?;
    let diagnostic = Diagnostic::new(Code::V2001, file_spot(second), "the project has two config files");
    let diagnostic = diagnostic.label("a second config").secondary(first, "the other config");
    Some(diagnostic.help("keep one of `vibranium.config.yaml` and `vibranium.config.json`"))
}

/// V2001 for an ID declared twice in one file and V2006 for a reserved one.
fn within_file(source: &Source<'_>, diagnostics: &mut Diagnostics) {
    let mut seen: HashMap<&str, SourceSpan> = HashMap::new();
    for node in declared(source) {
        let Some(id) = node.as_scalar().map(|scalar| scalar.text.as_str()) else { continue };
        if RESERVED.contains(&id) {
            let message = format!("`{id}` is a reserved name and cannot be an ID");
            let diagnostic = Diagnostic::new(Code::V2006, node.span, message).label("reserved");
            diagnostics.push(diagnostic.help(format!("pick another ID; `{id}` is a template root")));
        }
        match seen.get(id) {
            Some(first) => diagnostics.push(duplicate(id, node.span, *first)),
            None => {
                seen.insert(id, node.span);
            }
        }
    }
}

/// V2006 for an `http.tls.clients` entry with the ID `none`, which `clientCert: none` means
/// sending no certificate.
fn no_cert_id(client: &Node) -> Option<Diagnostic> {
    let id = client.get("id").filter(|id| id.as_str() == Some(NO_CLIENT_CERT))?;
    let message = format!("`{NO_CLIENT_CERT}` is a reserved name and cannot be a client certificate ID");
    let diagnostic = Diagnostic::new(Code::V2006, id.span, message).label("reserved");
    Some(diagnostic.help(format!("pick another ID; `clientCert: {NO_CLIENT_CERT}` sends no certificate")))
}

/// V2006 for a plugin whose ID is a built-in report format: `formats: [junit]` would name both
/// (D879).
fn format_id(id: &Node) -> Option<Diagnostic> {
    let name = id.as_str().filter(|name| REPORT_FORMATS.contains(name))?;
    let message = format!("`{name}` is a built-in report format and cannot be a plugin ID");
    let diagnostic = Diagnostic::new(Code::V2006, id.span, message).label("reserved");
    Some(diagnostic.help(format!("pick another ID; `reports.formats: [{name}]` names the built-in one")))
}

fn duplicate(id: &str, span: SourceSpan, first: SourceSpan) -> Diagnostic {
    let diagnostic = Diagnostic::new(Code::V2001, span, format!("duplicate ID `{id}`")).label("declared again");
    let diagnostic = diagnostic.secondary(first, "first declared here");
    diagnostic.help("IDs are unique within a file across every kind; rename one")
}

/// The file's `id:` key, which the path makes redundant (D886): V2007 when it does not match the
/// path, else V1019. Either way the fix deletes the line.
fn explicit_id(source: &Source<'_>) -> Option<Diagnostic> {
    let derived = source.id.as_deref()?;
    let entry = source.root.entry("id")?;
    let written = entry.value.as_scalar()?.text.as_str();
    let diagnostic = if written == derived {
        let message = "the file ID comes from the path; `id:` is no longer used";
        Diagnostic::new(Code::V1019, entry.key_span, message).label("old spelling").help("remove it (D886)")
    } else {
        let message = format!("the file ID is `{derived}` from its path, not `{written}`");
        let found = Diagnostic::new(Code::V2007, entry.value.span, message).label("does not match the path");
        found.help("remove the `id:` key; rename the file to change its ID")
    };
    let json = Path::new(source.path).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
    let lines = (!json).then(|| whole_lines(source.text, entry)).flatten();
    let Some(range) = lines else { return Some(diagnostic) };
    let edit = TextEdit { file: source.file, range, new_text: String::new() };
    Some(diagnostic.fix(Fix::certain("Remove `id:`", vec![edit])))
}

/// Where a whole-file problem is shown: its `id:`, else its first key, else its start.
fn file_spot(source: &Source<'_>) -> SourceSpan {
    let first = source.root.entries().first().map(|entry| entry.key_span);
    source.root.get("id").map(|node| node.span).or(first).unwrap_or(source.root.span)
}
