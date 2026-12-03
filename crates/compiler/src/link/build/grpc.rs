//! The compile rules of a `grpc` api (D780): it posts its `body`, encoded by the rpc's input
//! message at run time, to `/<service>/<rpc>`; the call names the `.proto` that encodes it.

use vc_model::{GrpcCall, Method, Part, Protocol, Template};
use vc_parser::Node;

use super::protocol::ProtocolRules;
use crate::grpc;
use crate::link::data::Data;
use crate::link::grpc::kind;
use crate::link::project::{self, Source};

/// `grpc`: always `POST`, to the path the file's `grpc.service` and the api's `rpc` make.
pub struct GrpcRules;

impl ProtocolRules for GrpcRules {
    fn protocol(&self) -> Protocol {
        Protocol::Grpc
    }

    fn method(&self, _: &Node) -> Method {
        Method::Post
    }

    fn path(&self, source: &Source<'_>, api: &Node) -> Option<Template> {
        let (service, rpc) = (service(source)?, rpc_name(api)?);
        Some(Template { parts: vec![Part::Literal(format!("/{service}/{rpc}"))] })
    }
}

/// What the `grpc` api `api` calls; `None` on another type or when a name is missing.
pub fn call((source, data): (&Source<'_>, &Data<'_>), api: &Node) -> Option<GrpcCall> {
    if project::protocol(source.root, api) != Protocol::Grpc {
        return None;
    }
    let (service, rpc) = (service(source)?.to_owned(), rpc_name(api)?.to_owned());
    let Some((name, _)) = grpc::named(source) else { return Some(GrpcCall { service, rpc, proto: None, kind: None }) };
    let protos = data.protos();
    let pool = protos.built(name).and_then(|built| built.as_ref().ok());
    let method =
        pool.and_then(|pool| pool.get_service_by_name(&service)?.methods().find(|method| method.name() == rpc));
    let proto = protos.path(name).map(str::to_owned);
    Some(GrpcCall { service, rpc, proto, kind: method.as_ref().map(kind) })
}

/// The api's `grpc.rpc`.
fn rpc_name(api: &Node) -> Option<&str> {
    project::text(api.get("grpc")?, "rpc")
}

/// The file's `grpc.service`.
fn service<'n>(source: &Source<'n>) -> Option<&'n str> {
    project::text(source.root.get("grpc")?, "service")
}
