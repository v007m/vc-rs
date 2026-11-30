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
