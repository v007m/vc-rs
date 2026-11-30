//! The descriptors a run's `grpc` calls encode and decode messages with (D788, D811): each
//! `.proto` the program compiled, decoded once per run.

use std::collections::HashMap;
use std::fmt;

use prost_reflect::{DescriptorPool, MethodDescriptor};
use vc_model::{GrpcCall, Program};

/// Every `.proto`'s descriptors, by the file's project path; an entry that did not decode holds
/// why.
#[derive(Default)]
pub struct Descriptors {
    by_proto: HashMap<String, Result<DescriptorPool, String>>,
}

impl fmt::Debug for Descriptors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut protos: Vec<_> = self.by_proto.keys().collect();
        protos.sort_unstable();
        f.debug_set().entries(protos).finish()
    }
}

impl Descriptors {
    /// The descriptors of every `.proto` `program` compiled, each decoded once.
    #[must_use]
    pub fn decode(program: &Program) -> Self {
        let decoded = |bytes: &Vec<u8>| DescriptorPool::decode(bytes.as_slice()).map_err(|error| error.to_string());
        let by_proto = program.descriptors.iter().map(|(proto, bytes)| (proto.clone(), decoded(bytes))).collect();
        Self { by_proto }
    }

    /// The rpc `call` names, from its `.proto`'s descriptors.
    ///
    /// # Errors
    ///
    /// Why it cannot be found: the api reads its descriptors by reflection, its `.proto` was not
    /// compiled or did not decode, or the file has no such service or rpc.
    pub(crate) fn method(&self, call: &GrpcCall) -> Result<MethodDescriptor, String> {
        let Some(proto) = &call.proto else {
            return Err(format!("{} reads its descriptors by reflection, which vc does not do yet", call.path()));
        };
        let pool = self.by_proto.get(proto).ok_or_else(|| format!("no descriptors were compiled for {proto}"))?;
        let pool = pool.as_ref().map_err(|error| format!("the descriptors of {proto} do not load: {error}"))?;
        let service = pool.get_service_by_name(&call.service);
        let service = service.ok_or_else(|| format!("{proto} has no service {}", call.service))?;
        let method = service.methods().find(|method| method.name() == call.rpc);
        method.ok_or_else(|| format!("{} has no rpc {}", call.service, call.rpc))
    }
}

#[cfg(test)]
#[path = "descriptors_tests.rs"]
mod tests;
