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
}

impl Protocol {
    /// Every type, in the order the docs list them.
    pub const ALL: [Self; 5] = [Self::Http, Self::Graphql, Self::Sse, Self::Websocket, Self::Grpc];

    /// The `type` value it is written as: `http`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Graphql => "graphql",
            Self::Sse => "sse",
            Self::Websocket => "websocket",
            Self::Grpc => "grpc",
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
            Self::Http | Self::Graphql | Self::Sse => StatusPattern::Class(2),
        }
    }

    /// The type written as `key`, as [`Protocol::key`] gives it.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|protocol| protocol.key() == key)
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
pub const PROTOCOL_KEYS: [(Protocol, ProtocolKeys); 5] = [
    (Protocol::Http, ProtocolKeys::Except(HTTP_NOT)),
    (Protocol::Graphql, ProtocolKeys::Only(GRAPHQL_KEYS)),
    (Protocol::Sse, ProtocolKeys::Except(SSE_NOT)),
    (Protocol::Websocket, ProtocolKeys::Except(WEBSOCKET_NOT)),
    (Protocol::Grpc, ProtocolKeys::Only(GRPC_KEYS)),
];

/// The keys an api of each type cannot do without, as dotted paths; a missing one is V1005.
pub const PROTOCOL_NEEDS: [(Protocol, &[&str]); 5] = [
    (Protocol::Http, &["path"]),
    (Protocol::Graphql, &["graphql.document"]),
    (Protocol::Sse, &["path"]),
    (Protocol::Websocket, &["path"]),
    (Protocol::Grpc, &["grpc.rpc"]),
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

/// An `http` api takes every key but `expect.errors`, a `graphql` response's (D345), and `sse`,
/// an `sse` api's settings (D385), and the stream keys `exchange` and `expect.messages` (D377).
const HTTP_NOT: AllowedKeys = AllowedKeys {
    api: &["sse", "exchange", "grpc", "graphql"],
    expect: &["errors", "messages", "statusMessage", "trailers"],
    call: &["exchange"],
};

/// An `sse` api sends its request as an `http` one does, and reads a stream instead of polling
/// it (D376).
const SSE_NOT: AllowedKeys =
    AllowedKeys { api: &["grpc", "graphql"], expect: &["errors", "statusMessage", "trailers"], call: &["poll"] };

/// A `websocket` api opens with a `GET` and no body: its messages are what it sends (D376).
const WEBSOCKET_NOT: AllowedKeys = AllowedKeys {
    api: &["method", "body", "sse", "grpc", "graphql"],
    expect: &["errors", "statusMessage", "trailers"],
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
    expect: &["status", "headers", "body", "timing", "cel", "custom", "errors", "replace"],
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
        "custom",
        "messages",
        "replace",
    ],
    call: &["vars", "auth", "headers", "body", "exchange", "expect", "save", "retry", "timeout"],
};

#[cfg(test)]
mod tests {
    use super::{AllowedKeys, PROTOCOL_KEYS, PROTOCOL_NEEDS, Protocol};
    use crate::StatusPattern;

    #[test]
    fn every_type_reads_back_from_its_key_and_has_its_keys() {
        for protocol in Protocol::ALL {
            assert_eq!(Protocol::from_key(protocol.key()), Some(protocol));
        }
        let keyed: Vec<_> = PROTOCOL_KEYS.iter().map(|(protocol, _)| *protocol).collect();
        assert_eq!(keyed, Protocol::ALL);
        let needing: Vec<_> = PROTOCOL_NEEDS.iter().map(|(protocol, _)| *protocol).collect();
        assert_eq!(needing, Protocol::ALL);
    }

    #[test]
    fn http_takes_all_but_errors_and_graphql_takes_away_method_and_body() {
        let [(_, http), (graphql, keys), ..] = PROTOCOL_KEYS;
        let (expect, call, api) =
            (|keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call, |keys: &AllowedKeys| keys.api);
        assert_eq!(
            (http.takes(api, "method"), http.takes(expect, "status"), http.takes(expect, "errors")),
            (true, true, false)
        );
        assert_eq!(graphql, Protocol::Graphql);
        assert_eq!((keys.takes(api, "method"), keys.takes(call, "body")), (false, false));
        assert_eq!((keys.takes(api, "body"), keys.takes(api, "graphql")), (false, true));
        assert!(keys.takes(expect, "status") && keys.takes(expect, "errors"));
    }

    #[test]
    fn sse_keeps_the_http_request_and_websocket_drops_method_and_body_and_neither_polls() {
        let [(_, http), _, (sse, sse_keys), (websocket, ws_keys), _] = PROTOCOL_KEYS;
        assert_eq!((sse, websocket), (Protocol::Sse, Protocol::Websocket));
        let (api, expect, call) =
            (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
        assert_eq!(["method", "body", "sse"].map(|key| sse_keys.takes(api, key)), [true; 3]);
        assert_eq!((sse_keys.takes(call, "body"), sse_keys.takes(call, "poll")), (true, false));
        let ws_api = ["method", "body", "sse", "path", "http"].map(|key| ws_keys.takes(api, key));
        assert_eq!(ws_api, [false, false, false, true, true]);
        assert_eq!(["body", "poll", "headers"].map(|key| ws_keys.takes(call, key)), [false, false, true]);
        assert!(
            ws_keys.takes(expect, "status") && !ws_keys.takes(expect, "errors") && !sse_keys.takes(expect, "errors")
        );
        assert!(!http.takes(api, "sse"));
        let needs: Vec<_> = PROTOCOL_NEEDS[2..4].iter().map(|(_, needs)| *needs).collect();
        assert_eq!(needs, [["path"], ["path"]]);
    }

    #[test]
    fn neither_http_nor_graphql_streams_and_a_websocket_sends() {
        let [(_, http), (_, graphql), ..] = PROTOCOL_KEYS;
        let (api, expect, call) =
            (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
        for keys in [http, graphql] {
            assert_eq!([keys.takes(api, "exchange"), keys.takes(call, "exchange")], [false; 2]);
            assert!(!keys.takes(expect, "messages"));
        }
        assert_eq!([Protocol::Http, Protocol::Graphql].map(Protocol::stream_shape), [None, None]);
        let [.., (_, sse_keys), (_, ws_keys), _] = PROTOCOL_KEYS;
        for keys in [sse_keys, ws_keys] {
            assert!(keys.takes(api, "exchange") && keys.takes(call, "exchange") && keys.takes(expect, "messages"));
        }
        let [sse, websocket] = [Protocol::Sse, Protocol::Websocket].map(|protocol| protocol.stream_shape().unwrap());
        assert_eq!((sse.sends, websocket.sends), (false, true));
        assert_eq!(sse.fields, ["event", "data", "id", "retry", "text"]);
        assert_eq!(websocket.fields, ["type", "data", "text", "code", "reason"]);
    }

    #[test]
    fn a_grpc_stream_sends_and_reads_data_or_error() {
        let grpc = Protocol::Grpc.stream_shape().unwrap();
        assert_eq!((grpc.sends, grpc.fields), (true, &["data", "error"][..]));
    }

    #[test]
    fn http_is_the_default_and_an_unknown_key_is_no_type() {
        assert_eq!(Protocol::default(), Protocol::Http);
        assert_eq!((Protocol::Http.key(), Protocol::Graphql.key()), ("http", "graphql"));
        assert_eq!((Protocol::Sse.key(), Protocol::Websocket.key()), ("sse", "websocket"));
        assert_eq!(Protocol::from_key("htp"), None);
        assert_eq!(Protocol::from_key("HTTP"), None);
    }

    #[test]
    fn a_message_names_each_type_after_the_article_it_is_read_with() {
        let named = Protocol::ALL.map(Protocol::named);
        assert_eq!(named, ["an `http`", "a `graphql`", "an `sse`", "a `websocket`", "a `grpc`"]);
    }

    #[test]
    fn a_websocket_call_succeeds_on_its_101_handshake_a_grpc_one_on_ok_and_the_rest_on_2xx() {
        let success = Protocol::ALL.map(Protocol::success_status);
        let ok = StatusPattern::Class(2);
        assert_eq!(success, [ok, ok, ok, StatusPattern::Code(101), StatusPattern::Grpc(0)]);
    }

    #[test]
    fn grpc_names_an_rpc_and_takes_no_http_request_keys_nor_polls() {
        let [.., (grpc, keys)] = PROTOCOL_KEYS;
        assert_eq!((grpc, Protocol::from_key("grpc")), (Protocol::Grpc, Some(Protocol::Grpc)));
        let (api, expect, call) =
            (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
        let api_keys = ["grpc", "body", "headers", "exchange", "timeout", "auth", "expect"];
        assert_eq!(api_keys.map(|key| keys.takes(api, key)), [true; 7]);
        let refused = ["method", "query", "path", "http", "sse", "operationId"];
        assert_eq!(refused.map(|key| keys.takes(api, key)), [false; 6]);
        let checks = ["status", "statusMessage", "headers", "trailers", "body", "messages"];
        assert_eq!(checks.map(|key| keys.takes(expect, key)), [true; 6]);
        assert!(!keys.takes(expect, "errors"));
        assert_eq!(["body", "exchange", "poll", "query"].map(|key| keys.takes(call, key)), [true, true, false, false]);
        assert_eq!(PROTOCOL_NEEDS[4], (Protocol::Grpc, &["grpc.rpc"][..]));
    }
}
