//! The checks of a `type: grpc` api file against the `.proto` its `grpc.proto` names (D783): the
//! file's `grpc` block (V1005), a named file not in the project (V2004), one that does not build
//! (V1018), a `service` or `rpc` it does not declare (V2319), an `exchange` that does not fit the
//! rpc's streaming kind (V2321) and a literal `body` that does not fit its input (V2320).
//! A file not given yet, or one whose service is asked for by reflection, is checked at run time.

use std::collections::HashSet;

use prost_reflect::{DescriptorPool, MethodDescriptor, ServiceDescriptor};
use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::{FileKind, Protocol, RpcKind, SourceFiles, SourcePath};
use vc_parser::{Entry, Node};

use super::data::Data;
use super::grpc_body;
use super::project::{self, Project, Source};
use super::reads::Listing;
use crate::grpc::{self, Broken};
use crate::suggest::{self, Misspelling};
use crate::{shape_check, shapes};

/// What the checks read beside the project.
pub struct Given<'g> {
    pub data: &'g Data<'g>,
    pub files: &'g SourceFiles,
    pub assets: Option<&'g Listing<'g>>,
}

/// Every problem of the project's `grpc` api files.
pub fn check(project: &Project<'_>, given: &Given<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::new();
    let mut broken = HashSet::new();
    for source in project.sources.iter().filter(|source| source.kind == FileKind::Api) {
        let apis = apis(source);
        if apis.is_empty() {
            continue;
        }
        if source.root.get("grpc").is_none() {
            let subject = Some("a file of `grpc` apis");
            diagnostics.push(shape_check::missing_key(source.root, shapes::root(FileKind::Api), ("grpc", subject)));
            continue;
        }
        let Some((name, node)) = grpc::named(source) else { continue };
        match given.data.protos().built(name) {
            Some(Ok(pool)) => diagnostics.extend(file(source, &apis, pool)),
            Some(Err(why)) if broken.insert(name) => diagnostics.push(unbuilt(given, (name, node), why)),
            Some(Err(_)) => {}
            None => diagnostics.extend(given.assets.and_then(|assets| absent(project, assets, (name, node)))),
        }
    }
    diagnostics
}

/// The file's `grpc` apis.
fn apis<'n>(source: &Source<'n>) -> Vec<&'n Node> {
    let apis = project::list(source.root, "apis").iter();
    apis.filter(|api| project::protocol(source.root, api) == Protocol::Grpc).collect()
}

/// V2319 for the file's `service`, else the checks of each api's `rpc`.
fn file(source: &Source<'_>, apis: &[&Node], pool: &DescriptorPool) -> Diagnostics {
    let Some(node) = source.root.get("grpc").and_then(|block| block.get("service")) else { return Diagnostics::new() };
    let Some(name) = node.as_str() else { return Diagnostics::new() };
    let Some(service) = pool.get_service_by_name(name) else {
        let names: Vec<String> = pool.services().map(|service| service.full_name().to_owned()).collect();
        return std::iter::once(undeclared(node, ("service", name), &names)).collect();
    };
    apis.iter().flat_map(|api| rpc(api, &service)).collect()
}

/// V2319 for an `rpc` the service does not declare; else V2321 and V2320.
fn rpc(api: &Node, service: &ServiceDescriptor) -> Vec<Diagnostic> {
    let Some(node) = api.get("grpc").and_then(|block| block.get("rpc")) else { return Vec::new() };
    let Some(name) = node.as_str() else { return Vec::new() };
    let Some(method) = service.methods().find(|method| method.name() == name) else {
        let names: Vec<String> = service.methods().map(|method| method.name().to_owned()).collect();
        return vec![undeclared(node, ("rpc", name), &names)];
    };
    let mut found: Vec<Diagnostic> = streaming(api, (node, &method)).into_iter().collect();
    found.extend(sends(api, &method));
    found.extend(api.get("body").map(|body| grpc_body::check(body, &method.input())).unwrap_or_default());
    found
}

/// The kind of `method`'s streaming.
pub fn kind(method: &MethodDescriptor) -> RpcKind {
    RpcKind::of(method.is_client_streaming(), method.is_server_streaming())
}

/// V2321 when a streaming rpc has no `exchange`, or a unary one has one.
fn streaming(api: &Node, (node, method): (&Node, &MethodDescriptor)) -> Option<Diagnostic> {
    let streams = kind(method).streams();
    match (streams, api.entry("exchange")) {
        (true, None) => {
            let text = format!("`{}` streams, so the api needs an `exchange`", method.name());
            let diagnostic = Diagnostic::new(Code::V2321, node.span, text).label("a streaming rpc");
            Some(diagnostic.help("add an `exchange` of the messages to send and the ones to wait for"))
        }
        (false, Some(entry)) => {
            let text = format!("`{}` is unary, so the api takes no `exchange`", method.name());
            let diagnostic = Diagnostic::new(Code::V2321, entry.key_span, text).label("only for a streaming rpc");
            let diagnostic = diagnostic.secondary(node.span, "one request, one response");
            Some(diagnostic.help("send the request as `body` and check the response with `expect`"))
        }
        _ => None,
    }
}

/// V2213 at each `send` of the `exchange` of a `method` whose client sends one message: its
/// request is the `body` (D829). Dropping the message would change the test, so there is no fix.
fn sends(api: &Node, method: &MethodDescriptor) -> Vec<Diagnostic> {
    if method.is_client_streaming() {
        return Vec::new();
    }
    let items = api.get("exchange").map(Node::items).unwrap_or_default();
    let sent = items.iter().filter_map(|item| item.entry("send"));
    let text = format!("`send` does not apply to `{}`, which takes one request", method.name());
    let refused = |send: &Entry| {
        Diagnostic::new(Code::V2213, send.key_span, text.clone())
            .label("its client does not stream")
            .help("send the request as the api's `body`, and write only `receive` items here")
    };
    sent.map(refused).collect()
}

/// V2319 for a `service` or `rpc` named `name` that is not among `names`.
fn undeclared(node: &Node, (what, name): (&str, &str), names: &[String]) -> Diagnostic {
    let known: Vec<&str> = names.iter().map(String::as_str).collect();
    let text = format!("the `.proto` declares no {what} `{name}`");
    let diagnostic = Diagnostic::new(Code::V2319, node.span, text).label(format!("no such {what}"));
    let diagnostic = diagnostic.note(format!("it declares: {}", suggest::quoted(&known)));
    suggest::hint(diagnostic, &Misspelling { word: name, span: node.span, known: &known })
}

/// V1018 for the file named `name` that does not build, at the spot `protox` names.
fn unbuilt(given: &Given<'_>, (name, node): (&str, &Node), why: &Broken) -> Diagnostic {
    let span = given.data.protos().span(given.files, why).unwrap_or(node.span);
    let text = format!("{name} does not compile: {}", why.message);
    let diagnostic = Diagnostic::new(Code::V1018, span, text).label("the `.proto` compiler stopped here");
    let diagnostic = if span == node.span { diagnostic } else { diagnostic.secondary(node.span, "named here") };
    diagnostic
        .help("fix the `.proto`; imports are looked up under `grpc.protoRoots`, and the well-known types are built in")
}

/// V2004 when the file named `name` is under no `grpc.protoRoots` folder.
fn absent(project: &Project<'_>, assets: &Listing<'_>, (name, node): (&str, &Node)) -> Option<Diagnostic> {
    let roots = grpc::roots(project);
    let listed =
        |root: &String| SourcePath::new(&grpc::joined(root, name)).is_ok_and(|path| assets.contains(path.as_str()));
    let present = roots.iter().any(listed);
    if present {
        return None;
    }
    let names: Vec<String> =
        grpc::wanted(project, assets).iter().filter_map(|path| grpc::import_name(&roots, path)).collect();
    let known: Vec<&str> = names.iter().map(String::as_str).collect();
    let text = format!("`grpc.proto` names `{name}`, which is under no `grpc.protoRoots` folder");
    let diagnostic = Diagnostic::new(Code::V2004, node.span, text).label("no such `.proto`");
    let diagnostic = diagnostic
        .note(format!("the roots: {}", suggest::quoted(&roots.iter().map(String::as_str).collect::<Vec<_>>())));
    Some(suggest::hint(diagnostic, &Misspelling { word: name, span: node.span, known: &known }))
}

#[cfg(test)]
#[path = "grpc_tests.rs"]
pub mod tests;
