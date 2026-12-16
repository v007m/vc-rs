//! What an api sends, by its protocol (D849, option A): the HTTP methods the agents policy
//! judges. A protocol that is not in the table fails closed: the call always asks.

use vc_model::{Api, ExchangeKind, Method, Protocol};

/// The methods one api of a protocol sends.
pub(super) type Sends = fn(&Api) -> Vec<Method>;

/// Each protocol's rule. A GraphQL operation, a gRPC, a JSON-RPC and a plugin call are `POST`s
/// whatever the api says; a WebSocket is opened with its method and sends with `POST`s; HTTP and
/// SSE send their method.
pub(super) const SENDS: [(Protocol, Sends); 7] = [
    (Protocol::Http, declared),
    (Protocol::Sse, declared),
    (Protocol::Graphql, post),
    (Protocol::Grpc, post),
    (Protocol::Websocket, websocket),
    (Protocol::Jsonrpc, post),
    (Protocol::Plugin, post),
];

/// The methods `api` sends; `None` for a protocol with no rule, which the gate makes ask.
pub fn sends(api: &Api) -> Option<Vec<Method>> {
    sends_by(&SENDS, api)
}

pub(super) fn sends_by(table: &[(Protocol, Sends)], api: &Api) -> Option<Vec<Method>> {
    table.iter().find(|(protocol, _)| *protocol == api.protocol).map(|(_, rule)| rule(api))
}

fn declared(api: &Api) -> Vec<Method> {
    vec![api.method]
}

fn post(_: &Api) -> Vec<Method> {
    vec![Method::Post]
}

fn websocket(api: &Api) -> Vec<Method> {
    let sends = api.exchange.iter().any(|item| matches!(item.kind, ExchangeKind::Send(_)));
    if sends { vec![api.method, Method::Post] } else { vec![api.method] }
}
