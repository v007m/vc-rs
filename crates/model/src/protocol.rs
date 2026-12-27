//! The protocol an api speaks, its `type` (D342), and the keys each type allows.

use serde::{Deserialize, Serialize};

use crate::StatusPattern;

/// What an api speaks: an api item's `type`, else its file's; `http` when neither sets one.
///
/// Each type is a strategy split into facets, one registry entry per layer, all keyed by this
/// value: the keys it allows ([`PROTOCOL_KEYS`]), its compile rules and its runtime.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum Protocol {
    /// `http`: a request and its response.
    #[default]
    Http,
    /// `graphql`: a GraphQL operation sent as a JSON `POST` (D343).
    Graphql,
    /// `sse`: server-sent events read from one request's streamed response (D376).
    Sse,
    /// `websocket`: messages sent and received over one WebSocket connection (D376).
    Websocket,
    /// `grpc`: one rpc of a gRPC service, its messages written as proto3 JSON (D780).
    Grpc,
    /// `jsonrpc`: one JSON-RPC 2.0 method call sent as a JSON `POST`, whose answer's `error`
    /// member fails the call unless `expect.error` checks it (D1142).
    Jsonrpc,
    /// An api type an executor plugin adds (D1165): its block, named after the type, is sent to
    /// the plugin. No `type` is written as `plugin`; the type's own name is.
    Plugin,
}

impl Protocol {
    /// Every type, in the order the docs list them.
    pub const ALL: [Self; 7] =
        [Self::Http, Self::Graphql, Self::Sse, Self::Websocket, Self::Grpc, Self::Jsonrpc, Self::Plugin];

    /// The `type` value it is written as: `http`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Graphql => "graphql",
            Self::Sse => "sse",
            Self::Websocket => "websocket",
            Self::Grpc => "grpc",
            Self::Jsonrpc => "jsonrpc",
            Self::Plugin => "plugin",
        }
    }

    /// Its key in backticks after the article a message reads it with: "an `sse`", "a
    /// `websocket`" (and "an `http`", read as "aitch").
    #[must_use]
    pub const fn named(self) -> &'static str {
        match self {
            Self::Http => "an `http`",
            Self::Graphql => "a `graphql`",
            Self::Sse => "an `sse`",
            Self::Websocket => "a `websocket`",
            Self::Grpc => "a `grpc`",
            Self::Jsonrpc => "a `jsonrpc`",
            Self::Plugin => "a plugin",
        }
    }

    /// The status a call of this type succeeds on (D386): the one its `expect` checks, its
    /// `saveOn` defaults to and its `cleanup` registers on when the api writes no `expect.status`,
    /// and the head a stream opens on. `101` for `websocket`, the handshake; `0`, gRPC's `OK`,
    /// for `grpc` (D808); `2xx` for the rest.
    #[must_use]
    pub const fn success_status(self) -> StatusPattern {
        match self {
            Self::Websocket => StatusPattern::Code(101),
            Self::Grpc => StatusPattern::Grpc(0),
            Self::Http | Self::Graphql | Self::Sse | Self::Jsonrpc | Self::Plugin => StatusPattern::Class(2),
        }
    }

    /// The type written as `key`, as [`Protocol::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().filter(|protocol| *protocol != Self::Plugin).find(|protocol| protocol.key() == key)
    }

    /// The type an api's `type` value `written` names in a file that compiles: `http` when it
    /// writes none, and a plugin's type for a name no built-in type has (`kv`).
    #[must_use]
    pub fn written(written: Option<&str>) -> Self {
        written.map_or(Self::Http, |name| Self::from_key(name).unwrap_or(Self::Plugin))
    }

    /// Whether an api of this type takes `key` on its item, as [`PROTOCOL_KEYS`] lists it: an
    /// `http` api takes `path`, a `grpc` api or one of a plugin's type does not (D1795).
    #[must_use]
    pub fn takes_api_key(self, key: &str) -> bool {
        PROTOCOL_KEYS
            .iter()
            .find(|(listed, _)| *listed == self)
            .is_some_and(|(_, keys)| keys.takes(|keys| keys.api, key))
    }
}

/// The keys an api of one type may set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_enums,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub enum ProtocolKeys {
    /// Every key its shapes declare but these, which belong to other types.
    Except(AllowedKeys),
    /// Only these; any other key of the same place is V2213.
    Only(AllowedKeys),
}

impl ProtocolKeys {
    /// Whether `key`, written at the place `at` picks from [`AllowedKeys`], applies.
    #[must_use]
    pub fn takes(&self, at: fn(&AllowedKeys) -> &'static [&'static str], key: &str) -> bool {
        match self {
            Self::Except(keys) => !at(keys).contains(&key),
            Self::Only(keys) => at(keys).contains(&key),
        }
    }
}

/// The keys a type lists, at each place they are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct AllowedKeys {
    /// On the api item.
    pub api: &'static [&'static str],
    /// In an `expect` or a `poll.until`, on the api or on a call that reaches it.
    pub expect: &'static [&'static str],
    /// On a test or step that calls the api: the request and check keys.
    pub call: &'static [&'static str],
}

/// Each type with the keys it allows (see the syntax reference, "Api types"). The compiler's
/// V2213 comes from this one table.
pub const PROTOCOL_KEYS: [(Protocol, ProtocolKeys); 7] = [
    (Protocol::Http, ProtocolKeys::Except(HTTP_NOT)),
    (Protocol::Graphql, ProtocolKeys::Only(GRAPHQL_KEYS)),
    (Protocol::Sse, ProtocolKeys::Except(SSE_NOT)),
    (Protocol::Websocket, ProtocolKeys::Except(WEBSOCKET_NOT)),
    (Protocol::Grpc, ProtocolKeys::Only(GRPC_KEYS)),
    (Protocol::Jsonrpc, ProtocolKeys::Only(JSONRPC_KEYS)),
    (Protocol::Plugin, ProtocolKeys::Only(PLUGIN_KEYS)),
];

/// The keys an api of each type cannot do without, as dotted paths; a missing one is V1005.
pub const PROTOCOL_NEEDS: [(Protocol, &[&str]); 7] = [
    (Protocol::Http, &["path"]),
    (Protocol::Graphql, &["graphql.document"]),
    (Protocol::Sse, &["path"]),
    (Protocol::Websocket, &["path"]),
    (Protocol::Grpc, &["grpc.rpc"]),
    (Protocol::Jsonrpc, &["jsonrpc.method"]),
    (Protocol::Plugin, &[]),
];

/// What a stream type's `exchange` holds (D377, D379): whether it sends, and the fields of the
/// messages it receives, which a `receive` check or an `expect.messages` entry may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "vc-model data type, shared across the workspace; every user is in this repo (D160)"
)]
pub struct StreamShape {
    /// Whether a `send` item applies; on a type that only receives it is V2213.
    pub sends: bool,
    /// The fields of each message; any other is V1004.
    pub fields: &'static [&'static str],
}

/// Each stream type with its [`StreamShape`]; a type not listed has no stream.
///
/// A `grpc` message is one reply in proto3 JSON under `data`, or the reason a reply did not
/// decode under `error`; whether its `send` items apply depends on the rpc (D829).
pub const STREAM_SHAPES: [(Protocol, StreamShape); 3] = [
    (Protocol::Sse, StreamShape { sends: false, fields: &["event", "data", "id", "retry", "text"] }),
    (Protocol::Websocket, StreamShape { sends: true, fields: &["type", "data", "text", "code", "reason"] }),
    (Protocol::Grpc, StreamShape { sends: true, fields: &["data", "error"] }),
];

impl Protocol {
    /// Its [`StreamShape`]; `None` on a type that does not stream.
    #[must_use]
    pub fn stream_shape(self) -> Option<&'static StreamShape> {
        STREAM_SHAPES.iter().find(|(protocol, _)| *protocol == self).map(|(_, shape)| shape)
    }
}

/// An `http` api takes every key but `expect.errors`, a `graphql` response's (D345), `expect.error`,
/// a `jsonrpc` answer's (D1144), and `sse`, an `sse` api's settings (D385), and the stream keys
/// `exchange` and `expect.messages` (D377). No api type takes a `command:` step's checks
/// (`exitCode`, `stdout`, `stderr`, D1149).
const HTTP_NOT: AllowedKeys = AllowedKeys {
    api: &["sse", "exchange", "grpc", "graphql", "jsonrpc"],
    expect: &["errors", "error", "messages", "statusMessage", "trailers", "exitCode", "stdout", "stderr"],
    call: &["exchange"],
};

/// An `sse` api sends its request as an `http` one does, and reads a stream instead of polling
/// it (D376).
const SSE_NOT: AllowedKeys = AllowedKeys {
    api: &["grpc", "graphql", "jsonrpc"],
    expect: &["errors", "error", "statusMessage", "trailers", "exitCode", "stdout", "stderr"],
    call: &["poll"],
};

/// A `websocket` api opens with a `GET` and no body: its messages are what it sends (D376). It
/// reads no model's answer, so `ai` does not apply (D1173).
const WEBSOCKET_NOT: AllowedKeys = AllowedKeys {
    api: &["method", "body", "sse", "grpc", "graphql", "jsonrpc", "ai"],
    expect: &["errors", "error", "statusMessage", "trailers", "exitCode", "stdout", "stderr", "ai", "rate"],
    call: &["body", "poll"],
};

/// A `graphql` api always sends `POST` with its `graphql` block (D343, D852): no `method`, and no
/// `body` on the api or on a call.
const GRAPHQL_KEYS: AllowedKeys = AllowedKeys {
    api: &[
        "id",
        "name",
        "path",
        "type",
        "vars",
        "query",
        "headers",
        "graphql",
        "auth",
        "timeout",
        "http",
        "expect",
        "save",
        "saveOn",
        "effect",
        "cleanup",
        "operationId",
        "beforeRequest",
        "afterResponse",
        "deprecated",
    ],
    expect: &["status", "headers", "body", "timing", "cel", "scores", "custom", "errors", "replace"],
    call: &["vars", "auth", "headers", "query", "expect", "save", "poll", "retry", "timeout"],
};

/// A `jsonrpc` api always sends `POST` with its `jsonrpc` block, wrapped in the JSON-RPC 2.0
/// envelope (D1143): no `method`, and no `body` on the api or on a call. Its answer's `error` is
/// checked with `expect.error` (D1144).
const JSONRPC_KEYS: AllowedKeys = AllowedKeys {
    api: &[
        "id",
        "name",
        "path",
        "type",
        "vars",
        "query",
        "headers",
        "jsonrpc",
        "auth",
        "timeout",
        "http",
        "expect",
        "save",
        "saveOn",
        "effect",
        "cleanup",
        "operationId",
        "beforeRequest",
        "afterResponse",
        "deprecated",
    ],
    expect: &["status", "headers", "body", "timing", "cel", "scores", "custom", "error", "replace"],
    call: &["vars", "auth", "headers", "query", "expect", "save", "poll", "retry", "timeout"],
};

/// A `grpc` api names an rpc of its file's service and sends one message, or a stream of them
/// (D780): no `method`, `query` or `path`, and no polling. Its response adds `statusMessage` and
/// `trailers` (D784).
const GRPC_KEYS: AllowedKeys = AllowedKeys {
    api: &[
        "id",
        "name",
        "type",
        "grpc",
        "vars",
        "headers",
        "body",
        "auth",
        "timeout",
        "exchange",
        "expect",
        "save",
        "saveOn",
        "effect",
        "cleanup",
        "beforeRequest",
        "afterResponse",
        "deprecated",
    ],
    expect: &[
        "status",
        "statusMessage",
        "headers",
        "trailers",
        "body",
        "timing",
        "cel",
        "scores",
        "custom",
        "messages",
        "replace",
    ],
    call: &["vars", "auth", "headers", "body", "exchange", "expect", "save", "retry", "timeout"],
};

/// A plugin type's api sends its block, named after the type, to the plugin (D1163): no
/// `method`, `path`, `query`, `headers`, `auth` or `body`, as the plugin makes the request. The
/// block is not listed here; its key is the type's name.
const PLUGIN_KEYS: AllowedKeys = AllowedKeys {
    api: &[
        "id",
        "name",
        "type",
        "vars",
        "timeout",
        "http",
        "expect",
        "save",
        "saveOn",
        "effect",
        "cleanup",
        "beforeRequest",
        "afterResponse",
        "deprecated",
    ],
    expect: &["status", "headers", "body", "timing", "cel", "scores", "custom", "replace"],
    call: &["vars", "expect", "save", "retry", "timeout"],
};

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
