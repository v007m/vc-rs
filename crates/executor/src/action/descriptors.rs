//! The descriptors a run's `grpc` calls encode and decode messages with (D788, D811): each
//! `.proto` the program compiled, decoded once per run, and each service a `reflection: true`
//! api calls, asked of its server once per run (D836).

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use prost_reflect::{DescriptorPool, MethodDescriptor};
use tokio::sync::OnceCell;
use vc_model::{GrpcCall, Program};

/// Every `.proto`'s descriptors, by the file's project path; an entry that did not decode holds
/// why. Every reflected service's slot, filled by its first call.
#[derive(Default)]
pub struct Descriptors {
    by_proto: HashMap<String, Result<DescriptorPool, String>>,
    reflected: BTreeMap<String, OnceCell<DescriptorPool>>,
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
    /// slot for each service its apis reflect.
    #[must_use]
    pub fn decode(program: &Program) -> Self {
        let decoded = |bytes: &Vec<u8>| DescriptorPool::decode(bytes.as_slice()).map_err(|error| error.to_string());
        let by_proto = program.descriptors.iter().map(|(proto, bytes)| (proto.clone(), decoded(bytes))).collect();
        let calls = program.apis.values().filter_map(|api| api.grpc.as_ref());
        let reflected = calls.filter(|call| call.proto.is_none()).map(|call| (call.service.clone(), OnceCell::new()));
        Self { by_proto, reflected: reflected.collect() }
    }

    /// The slot of `service`'s reflected descriptors, if an api reflects it.
    pub(crate) fn slot(&self, service: &str) -> Option<&OnceCell<DescriptorPool>> {
        self.reflected.get(service)
    }

    /// The rpc `call` names, from its `.proto`'s descriptors or those its server reflected.
    ///
    /// # Errors
    ///
    /// Why it cannot be found: its `.proto` was not compiled or did not decode, its service was
    /// not reflected, or the descriptors have no such service or rpc.
    pub(crate) fn method(&self, call: &GrpcCall) -> Result<MethodDescriptor, String> {
        let Some(proto) = &call.proto else {
            let pool = self.slot(&call.service).and_then(OnceCell::get);
            let pool = pool.ok_or_else(|| format!("the server has not reflected {}", call.service))?;
            return found(pool, call, "the server's reflection");
        };
        let pool = self.by_proto.get(proto).ok_or_else(|| format!("no descriptors were compiled for {proto}"))?;
        let pool = pool.as_ref().map_err(|error| format!("the descriptors of {proto} do not load: {error}"))?;
        found(pool, call, proto)
    }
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
