//! The descriptors a run's `grpc` calls encode and decode messages with (D788, D811): each
//! `.proto` the program compiled, decoded once per run, and each service a `reflection: true`
//! api calls, asked of each server it is called on once per run (D836, D1761).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::future::Future;

use http::Uri;
use prost_reflect::{DescriptorPool, MethodDescriptor};
use tokio::sync::{OnceCell, SetError};
use vc_model::{Failure, GrpcCall, Program};

/// The run's descriptors as one call reads them: with the URL its rpc goes to, whose server's
/// reflection a `reflection: true` api reads (D1761); `None` reads only compiled ones.
pub type DescriptorsAt<'d> = (&'d Descriptors, Option<&'d Uri>);

/// Every `.proto`'s descriptors, by the file's project path; an entry that did not decode holds
/// why. Every reflected service's servers, each slot filled by that server's first call.
#[derive(Default)]
pub struct Descriptors {
    by_proto: HashMap<String, Result<DescriptorPool, String>>,
    reflected: BTreeMap<String, Reflected>,
}

impl fmt::Debug for Descriptors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut protos: Vec<_> = self.by_proto.keys().collect();
        protos.sort_unstable();
        f.debug_set().entries(protos).entries(self.reflected.keys()).finish()
    }
}

impl Descriptors {
    /// The descriptors of every `.proto` `program` compiled, each decoded once, and an empty
    /// chain of slots for each service its apis reflect.
    #[must_use]
    pub fn decode(program: &Program) -> Self {
        let decoded = |bytes: &Vec<u8>| DescriptorPool::decode(bytes.as_slice()).map_err(|error| error.to_string());
        let by_proto = program.descriptors.iter().map(|(proto, bytes)| (proto.clone(), decoded(bytes))).collect();
        let calls = program.apis.values().filter_map(|api| api.grpc.as_ref());
        let reflected =
            calls.filter(|call| call.proto.is_none()).map(|call| (call.service.clone(), Reflected::default()));
        Self { by_proto, reflected: reflected.collect() }
    }

    /// The servers' slots of `service`'s reflected descriptors, if an api reflects it.
    pub(super) fn reflected(&self, service: &str) -> Option<&Reflected> {
        self.reflected.get(service)
    }

    /// The rpc `call` names, from its `.proto`'s descriptors or those the server `url` is on
    /// reflected.
    ///
    /// # Errors
    ///
    /// Why it cannot be found: its `.proto` was not compiled or did not decode, its service was
    /// not reflected by that server, or the descriptors have no such service or rpc.
    pub(crate) fn method(&self, call: &GrpcCall, url: Option<&Uri>) -> Result<MethodDescriptor, String> {
        let Some(proto) = &call.proto else {
            let server = url.map(|url| server(url, call));
            let reflected = self.reflected(&call.service).zip(server.as_deref());
            let pool = reflected.and_then(|(reflected, server)| reflected.get(server));
            let pool = pool.ok_or_else(|| format!("the server has not reflected {}", call.service))?;
            return found(pool, call, "the server's reflection");
        };
        let pool = self.by_proto.get(proto).ok_or_else(|| format!("no descriptors were compiled for {proto}"))?;
        let pool = pool.as_ref().map_err(|error| format!("the descriptors of {proto} do not load: {error}"))?;
        found(pool, call, proto)
    }
}

/// One service's reflected descriptors: a slot per server, chained (D1761, D1768). A server
/// claims the first slot no server holds before it asks, and the chain grows a slot when every
/// one is held, so a call waits only on an ask for its own server. Each cell is written once, so
/// no lock is needed (D113).
#[derive(Default)]
pub(super) struct Reflected {
    server: OnceCell<String>,
    pool: OnceCell<DescriptorPool>,
    next: OnceCell<Box<Self>>,
}

impl Reflected {
    /// The descriptors `server` reflected, once its ask is answered. Slots are claimed in order,
    /// so the first unclaimed one ends the search.
    pub(super) fn get(&self, server: &str) -> Option<&DescriptorPool> {
        let mut slot = self;
        loop {
            if slot.server.get()? == server {
                return slot.pool.get();
            }
            slot = slot.next.get().map(Box::as_ref)?;
        }
    }

    /// The descriptors `server` reflected, asked with `ask` when its slot holds none. Concurrent
    /// calls for one server wait for one ask, and calls for other servers do not wait on it; a
    /// failed ask is not kept, so a waiting or later call asks again.
    ///
    /// # Errors
    ///
    /// The failure of the ask this call made.
    pub(super) async fn get_or_ask<F, Fut>(&self, server: &str, ask: F) -> Result<&DescriptorPool, Failure>
    where
        F: Fn() -> Fut + Sync,
        Fut: Future<Output = Result<DescriptorPool, Failure>> + Send,
    {
        let mut slot = self;
        loop {
            match slot.claim(server) {
                Some(true) => return slot.pool.get_or_try_init(&ask).await,
                Some(false) => slot = Box::as_ref(slot.next.get_or_init(|| async { Box::default() }).await),
                None => tokio::task::yield_now().await,
            }
        }
    }

    /// Whether this slot is `server`'s, claiming it when no server holds it; `None` while another
    /// call is claiming it.
    fn claim(&self, server: &str) -> Option<bool> {
        if let Some(held) = self.server.get() {
            return Some(held == server);
        }
        match self.server.set(server.to_owned()) {
            Ok(()) => Some(true),
            Err(SetError::AlreadyInitializedError(_)) => self.server.get().map(|held| held == server),
            Err(SetError::InitializingError(_)) => None,
        }
    }
}

/// The server a reflected rpc's `url` goes to, as the reflection slots key it (D1769): the URL's
/// host, its port (the scheme's own, 80 for `http` and `grpc` or 443 for `https` and `grpcs`,
/// when it names none) and the path before `/<service>/<rpc>`, where its reflection service is.
/// Userinfo is not part of it.
pub(super) fn server(url: &Uri, call: &GrpcCall) -> String {
    let host = url.host().unwrap_or_default();
    let port = url.port_u16().or_else(|| default_port(url.scheme_str()?));
    let at = port.map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
    format!("{at}{}", prefix(url, call))
}

/// The port a URL of each scheme goes to when it names none.
const DEFAULT_PORTS: [(&str, u16); 4] = [("http", 80), ("grpc", 80), ("https", 443), ("grpcs", 443)];

/// The port a URL of `scheme` goes to when it names none.
fn default_port(scheme: &str) -> Option<u16> {
    DEFAULT_PORTS.iter().find(|(named, _)| *named == scheme).map(|&(_, port)| port)
}

/// The path of the rpc `call` names at `url` before its `/<service>/<rpc>`.
pub(super) fn prefix<'u>(url: &'u Uri, call: &GrpcCall) -> &'u str {
    url.path().strip_suffix(&call.path()).unwrap_or_default()
}

/// The rpc `call` names in `pool`, which `from` describes where it came from.
fn found(pool: &DescriptorPool, call: &GrpcCall, from: &str) -> Result<MethodDescriptor, String> {
    let service = pool.get_service_by_name(&call.service);
    let service = service.ok_or_else(|| format!("unknown service `{}` in {from}", call.service))?;
    let method = service.methods().find(|method| method.name() == call.rpc);
    method.ok_or_else(|| format!("unknown rpc `{}` in `{}`", call.rpc, call.service))
}

#[cfg(test)]
#[path = "descriptors_tests.rs"]
mod tests;
