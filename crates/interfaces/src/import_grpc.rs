//! The gRPC part of an import draft (D840): an api file's `grpc` block and an api per rpc.

use serde_json::Value;

/// The `grpc` block of a drafted api file and its apis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DraftGrpc {
    /// `grpc.service`, the full name (`orders.v1.OrderService`).
    pub service: String,
    /// `grpc.proto`, its import name under a proto root; `None` writes `reflection: true`.
    pub proto: Option<String>,
    /// One api per rpc, in the service's order.
    pub rpcs: Vec<DraftRpc>,
}

/// One api of a [`DraftGrpc`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built or matched in other crates, shared across the workspace; every user is in this repo (D160)"
)]
pub struct DraftRpc {
    /// The camelCase ID within its file.
    pub id: String,
    /// `name`.
    pub name: Option<String>,
    /// `rpc`, the method's name (`GetOrder`).
    pub rpc: String,
    /// `body`: the request message as JSON, when the client sends one message.
    pub body: Option<Value>,
    /// `exchange`: the items of a streaming rpc, in order.
    pub exchange: Vec<Value>,
}
