//! What an api does to the service it calls, by its protocol (D849): the effect the agents policy
//! judges, for an agent's calls and a loop's `call:` tools (D1375). An api's own `effect:` wins.
//! A protocol that is not in the table counts as a change, so a new protocol fails closed.

use vc_model::{Api, BodySpec, Effect, ExchangeKind, Protocol};
use vc_parser::OperationKind;

/// The effects one api of a protocol has.
pub type Effects = fn(&Api) -> Vec<Effect>;

/// Each protocol's rule. HTTP and SSE have their method's effect; a GraphQL operation has its
/// kind's; a gRPC, JSON-RPC or plugin call changes (D1143); a WebSocket is opened with its method
/// and its sends change.
pub const EFFECTS: [(Protocol, Effects); 7] = [
    (Protocol::Http, by_method),
    (Protocol::Sse, by_method),
    (Protocol::Graphql, graphql),
    (Protocol::Grpc, change),
    (Protocol::Websocket, websocket),
    (Protocol::Jsonrpc, change),
    (Protocol::Plugin, change),
];

/// The effects `api` has: the one it states, else its protocol's rule; a protocol with no rule
/// changes.
#[must_use]
pub fn effects(api: &Api) -> Vec<Effect> {
    effects_by(&EFFECTS, api)
}

pub fn effects_by(table: &[(Protocol, Effects)], api: &Api) -> Vec<Effect> {
    if let Some(stated) = api.effect {
        return vec![stated];
    }
    table
        .iter()
        .find(|(protocol, _)| *protocol == api.protocol)
        .map_or_else(|| vec![Effect::Change], |(_, rule)| rule(api))
}

fn by_method(api: &Api) -> Vec<Effect> {
    vec![Effect::of_method(api.method)]
}

fn change(_: &Api) -> Vec<Effect> {
    vec![Effect::Change]
}

/// A query reads; a mutation, a subscription, an operation that cannot be read and one named but
/// not found change. A document with several operations and no `operationName` reads only when
/// every one is a query.
fn graphql(api: &Api) -> Vec<Effect> {
    let BodySpec::Graphql(body) = &api.body else { return vec![Effect::Change] };
    let Ok(document) = vc_parser::parse_document(&body.document) else { return vec![Effect::Change] };
    let named = |name: &&vc_parser::GraphqlOperation| {
        body.operation_name.as_ref().is_none_or(|wanted| name.name.as_ref() == Some(wanted))
    };
    let chosen: Vec<_> = document.operations.iter().filter(named).collect();
    let reads = !chosen.is_empty() && chosen.iter().all(|operation| operation.kind == OperationKind::Query);
    vec![if reads { Effect::Read } else { Effect::Change }]
}

fn websocket(api: &Api) -> Vec<Effect> {
    let sends = api.exchange.iter().any(|item| matches!(item.kind, ExchangeKind::Send(_)));
    if sends { vec![Effect::of_method(api.method), Effect::Change] } else { vec![Effect::of_method(api.method)] }
}

#[cfg(test)]
mod tests {
    use vc_model::Effect;

    use super::{EFFECTS, effects, effects_by};
    use crate::testing::{feed_api, feed_program};

    #[test]
    fn a_protocol_with_no_rule_changes_and_a_stated_effect_wins() {
        let program = feed_program(
            "type: jsonrpc\nbaseUrl: ${var.apiUrl}\napis:\n  - id: get\n    jsonrpc: {method: users.get}\n  - id: peek\n    effect: read\n    jsonrpc: {method: users.peek}\n",
        );
        assert_eq!(effects_by(&EFFECTS[..1], feed_api(&program, "get")), [Effect::Change], "fails closed");
        assert_eq!(effects(feed_api(&program, "peek")), [Effect::Read]);
    }
}
