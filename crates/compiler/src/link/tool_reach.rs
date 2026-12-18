//! The host rule (D1367): a var a `call:` tool sets from `tool`, the model's arguments, may not
//! reach where the called api's request goes or how it signs in: its file's `baseUrl`, the part
//! of its `path` before the first `/`, its `auth` and its file's, and the auth definitions they
//! name. Path segments and query values are percent-encoded (D278), so elsewhere a model-chosen
//! value cannot move the request to another host.

use vc_diagnostics::Diagnostic;
use vc_model::{Reference, Segment};
use vc_parser::Node;

use super::project::{self, Item, Project, Source};
use super::tools::{from_tool, reads_var, unfit};
use super::uses::piece_refs;

/// The references of one part of a request that only the author may set.
type Guarded<'a> = (&'static str, Vec<&'a Reference>);

/// V2224 for each var of the tool `entry` (written in `source`) that is set from `tool` and read
/// where the api `item`, `full`, decides its host or its auth.
pub fn check(
    project: &Project<'_>,
    (source, entry): (&Source<'_>, &Node),
    (item, full): (Item<'_>, &str),
) -> Vec<Diagnostic> {
    let names = from_tool(source, entry);
    let Some(vars) = entry.entry("vars").filter(|_| !names.is_empty()) else { return Vec::new() };
    let mut found = Vec::new();
    for (place, references) in guarded(project, item) {
        let Some(reference) = references.into_iter().find(|reference| reads_var(reference, &names)) else { continue };
        let name = match reference.path.segments.first() {
            Some(Segment::Key(key)) => key.as_str(),
            _ => "",
        };
        let message = format!("`vars.{name}` is set from the model's arguments and reaches {place} of `{full}`");
        let help =
            "pass the model's values as path segments, query values or the body; the host and auth stay the author's";
        found.push(unfit(vars.key_span, message, help).secondary(reference.span, "read here"));
    }
    found
}

/// What the api `item` reads where its host and auth are decided.
fn guarded<'a>(project: &Project<'a>, item: Item<'a>) -> Vec<Guarded<'a>> {
    let source = project.source(item);
    let root = source.root;
    let mut found: Vec<Guarded<'a>> = Vec::new();
    found.extend(root.get("baseUrl").map(|base| ("the `baseUrl`", read(source, base))));
    found.extend(item.node.get("path").map(|path| ("the host part of the `path`", host_part(source, path))));
    for auth in [item.node.get("auth"), root.get("auth")].into_iter().flatten() {
        found.push(("the `auth`", read(source, auth)));
        found.extend(definition(project, auth).map(|(config, def)| ("the auth", read(config, def))));
    }
    found
}

/// The references inside `node`.
fn read<'a>(source: &Source<'a>, node: &Node) -> Vec<&'a Reference> {
    let mut references = Vec::new();
    source.pieces(node.span, &[]).for_each(|piece| piece_refs(piece, &mut references));
    references
}

/// The references of `path` before its first `/`.
fn host_part<'a>(source: &Source<'a>, path: &Node) -> Vec<&'a Reference> {
    let range = path.span.byte_range();
    let slash = source.text.get(range.clone()).and_then(|text| text.find('/')).map_or(range.end, |at| range.start + at);
    read(source, path).into_iter().filter(|reference| reference.span.byte_range().start < slash).collect()
}

/// The config's auth definition the api's `auth` names, with the config.
fn definition<'p, 'a>(project: &'p Project<'a>, auth: &Node) -> Option<(&'p Source<'a>, &'a Node)> {
    let id = auth.as_str().or_else(|| project::text(auth, "use"))?;
    let config = project.config()?;
    let def = project::list(config.root, "auth").iter().find(|def| project::text(def, "id") == Some(id))?;
    Some((config, def))
}
