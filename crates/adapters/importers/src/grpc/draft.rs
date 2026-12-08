//! A gRPC draft: per service, its api file with `type: grpc`, the `grpc` block and an api per
//! rpc, a body skeleton for each message the client sends first, and an `exchange` for each
//! streaming rpc.

use indexmap::IndexMap;
use prost_reflect::{MethodDescriptor, ServiceDescriptor};
use serde_json::{Value, json};
use vc_interfaces::{DraftGroup, DraftGrpc, DraftRpc, ImportDraft, ImportNote, ImportOptions};

use super::skeleton::skeleton;
use crate::naming::{camel, free};
use crate::origin::without_user;

/// The base URL a `.proto` import drafts: the usual local port of a gRPC server.
const PLACEHOLDER: &str = "grpc://localhost:50051";

/// A `receive` that takes the next message, whatever it holds.
fn next_message() -> Value {
    json!({ "receive": { "data": { "match": {} } } })
}

/// The draft of `services`, read from `location`; `Err` with the reason when `--id` names one
/// file for several services.
pub fn draft(services: &[ServiceDescriptor], location: &str, opts: &ImportOptions) -> Result<ImportDraft, String> {
    let ids = file_ids(services, &opts.file_id)?;
    let mut notes = Vec::new();
    let reflected = location.contains("://");
    let origin = if reflected { without_user(location, &mut notes) } else { PLACEHOLDER.to_owned() };
    let mut draft = ImportDraft::default();
    for (service, file_id) in services.iter().zip(ids) {
        let group = group(service, file_id, (&origin, (!reflected).then_some(location)));
        draft.notes.extend(streamed(&group));
        draft.groups.push(group);
    }
    draft.notes.extend(notes.into_iter().map(|message| ImportNote { at: origin.clone(), message }));
    if !reflected {
        let message = format!("the base URL is a placeholder, {PLACEHOLDER}: set the config var to the server");
        draft.notes.push(ImportNote { at: "baseUrl".to_owned(), message });
    }
    if opts.tests || opts.negative || opts.auth {
        let message = "a gRPC import drafts no tests; call the apis from a test file".to_owned();
        draft.notes.push(ImportNote { at: location.to_owned(), message });
    }
    Ok(draft)
}

/// The file ID of each service: `given` (`--id`) when there is one service, else the
/// service's name without `Service`, lowercased, and numbered when two give the same.
fn file_ids(services: &[ServiceDescriptor], given: &str) -> Result<Vec<String>, String> {
    if !given.is_empty() {
        if let [_] = services {
            return Ok(vec![given.to_owned()]);
        }
        let names: Vec<&str> = services.iter().map(ServiceDescriptor::full_name).collect();
        return Err(format!(
            "`--id {given}` names one api file, but it defines {} services: {}; import without `--id`",
            names.len(),
            names.join(", ")
        ));
    }
    let mut ids: Vec<String> = Vec::new();
    for service in services {
        let short =
            service.name().strip_suffix("Service").filter(|stem| !stem.is_empty()).unwrap_or_else(|| service.name());
        let word: String = short.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        let word = if word.starts_with(|c: char| c.is_ascii_alphabetic()) { word } else { format!("s{word}") };
        ids.push(free(&word, ids.len(), |id| ids.iter().any(|taken| taken == id)));
    }
    Ok(ids)
}

/// The api file of `service`, its base URL `origin` held by a config var, its descriptors
/// from the `.proto` `proto` (`None`: from the server's reflection).
fn group(service: &ServiceDescriptor, file_id: String, (origin, proto): (&str, Option<&str>)) -> DraftGroup {
    let var = format!("{}Url", camel(&file_id));
    let rpcs = service.methods().map(|method| rpc(&method)).collect();
    DraftGroup {
        name: Some(service.full_name().to_owned()),
        base_url: Some(format!("${{var.{var}}}")),
        config_vars: IndexMap::from([(var, json!(origin))]),
        grpc: Some(DraftGrpc { service: service.full_name().to_owned(), proto: proto.map(str::to_owned), rpcs }),
        file_id,
        ..DraftGroup::default()
    }
}

/// The api of `method`: a unary or server-streaming rpc sends its skeleton as `body`; a client
/// or bidirectional stream sends it as the first `exchange` item. A streaming rpc then waits
/// for one message.
fn rpc(method: &MethodDescriptor) -> DraftRpc {
    let body = skeleton(&method.input());
    let (sends, streams) = (method.is_client_streaming(), method.is_server_streaming());
    let mut exchange = Vec::new();
    if sends {
        exchange.push(json!({ "send": body }));
    }
    if sends || streams {
        exchange.push(next_message());
    }
    DraftRpc {
        id: camel(method.name()),
        rpc: method.name().to_owned(),
        body: (!sends).then_some(body),
        exchange,
        ..DraftRpc::default()
    }
}

/// A note for each streaming rpc of `group`: its drafted `exchange` only waits for a message.
fn streamed(group: &DraftGroup) -> Vec<ImportNote> {
    let rpcs = group.grpc.iter().flat_map(|grpc| &grpc.rpcs).filter(|rpc| !rpc.exchange.is_empty());
    let note = |rpc: &DraftRpc| ImportNote {
        at: format!("{}#{}", group.file_id, rpc.id),
        message: "a streaming rpc: its `exchange` takes the next message; add what it should hold".to_owned(),
    };
    rpcs.map(note).collect()
}
