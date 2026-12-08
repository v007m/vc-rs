use serde::{Deserialize, Serialize};

/// What a `grpc` api calls (D780): its file's `grpc.service`, its own `rpc`, and where the
/// descriptors that encode its messages come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct GrpcCall {
    /// The full service name, package included: `shop.v1.Orders`.
    pub service: String,
    /// The rpc's name in the service: `GetOrder`.
    pub rpc: String,
    /// The `.proto` file's project path, its descriptors in [`crate::Program::descriptors`];
    /// `None` when the file sets `reflection: true` and the server is asked at run time (D782).
    pub proto: Option<String>,
    /// How the rpc streams, when the compile read it from the `.proto`; `None` under reflection.
    pub kind: Option<RpcKind>,
}

impl GrpcCall {
    /// The HTTP/2 path the call is posted to: `/<service>/<rpc>`.
    #[must_use]
    pub fn path(&self) -> String {
        format!("/{}/{}", self.service, self.rpc)
    }
}

/// Which side of an rpc streams (D783).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::exhaustive_enums, reason = "gRPC has exactly these four kinds; every user is in this repo (D160)")]
pub enum RpcKind {
    /// One request, one response.
    Unary,
    /// One request, a stream of responses.
    ServerStream,
    /// A stream of requests, one response.
    ClientStream,
    /// A stream each way.
    Bidi,
}

impl RpcKind {
    /// The kind of an rpc whose client and server sides stream as given.
    #[must_use]
    pub const fn of(client: bool, server: bool) -> Self {
        match (client, server) {
            (false, false) => Self::Unary,
            (false, true) => Self::ServerStream,
            (true, false) => Self::ClientStream,
            (true, true) => Self::Bidi,
        }
    }

    /// Whether either side streams, so the call takes an `exchange` (D783).
    #[must_use]
    pub const fn streams(self) -> bool {
        !matches!(self, Self::Unary)
    }
}

/// gRPC's status codes by name, each at its code: `OK` is 0, `UNAUTHENTICATED` 16.
const CODE_NAMES: [&str; 17] = [
    "OK",
    "CANCELLED",
    "UNKNOWN",
    "INVALID_ARGUMENT",
    "DEADLINE_EXCEEDED",
    "NOT_FOUND",
    "ALREADY_EXISTS",
    "PERMISSION_DENIED",
    "RESOURCE_EXHAUSTED",
    "FAILED_PRECONDITION",
    "ABORTED",
    "OUT_OF_RANGE",
    "UNIMPLEMENTED",
    "INTERNAL",
    "UNAVAILABLE",
    "DATA_LOSS",
    "UNAUTHENTICATED",
];

/// The gRPC status code named `name`, as written in capitals (`NOT_FOUND` is 5).
#[must_use]
pub fn grpc_code(name: &str) -> Option<u8> {
    CODE_NAMES.iter().position(|known| *known == name).and_then(|code| u8::try_from(code).ok())
}

/// The name of the gRPC status code `code`; `None` past 16.
#[must_use]
pub fn grpc_code_name(code: u8) -> Option<&'static str> {
    CODE_NAMES.get(usize::from(code)).copied()
}

#[cfg(test)]
mod tests {
    use super::{grpc_code, grpc_code_name};

    #[test]
    fn every_code_has_one_name_and_back() {
        for code in 0..=16 {
            let name = grpc_code_name(code).unwrap_or_default();
            assert_eq!(grpc_code(name), Some(code), "{name}");
        }
        assert_eq!((grpc_code("NOT_FOUND"), grpc_code("UNAUTHENTICATED")), (Some(5), Some(16)));
        assert_eq!((grpc_code("not_found"), grpc_code("")), (None, None));
        assert_eq!(grpc_code_name(17), None);
    }
}
