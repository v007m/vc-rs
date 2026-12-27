use super::{AllowedKeys, PROTOCOL_KEYS, PROTOCOL_NEEDS, Protocol};
use crate::StatusPattern;

#[test]
fn every_type_reads_back_from_its_key_and_has_its_keys() {
    for protocol in Protocol::ALL.into_iter().filter(|protocol| *protocol != Protocol::Plugin) {
        assert_eq!(Protocol::from_key(protocol.key()), Some(protocol));
    }
    assert_eq!(Protocol::from_key("plugin"), None, "no api writes `type: plugin`; it writes the type's name");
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
    let [(_, http), _, (sse, sse_keys), (websocket, ws_keys), ..] = PROTOCOL_KEYS;
    assert_eq!((sse, websocket), (Protocol::Sse, Protocol::Websocket));
    let (api, expect, call) =
        (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
    assert_eq!(["method", "body", "sse"].map(|key| sse_keys.takes(api, key)), [true; 3]);
    assert_eq!((sse_keys.takes(call, "body"), sse_keys.takes(call, "poll")), (true, false));
    let ws_api = ["method", "body", "sse", "path", "http"].map(|key| ws_keys.takes(api, key));
    assert_eq!(ws_api, [false, false, false, true, true]);
    assert_eq!(["body", "poll", "headers"].map(|key| ws_keys.takes(call, key)), [false, false, true]);
    assert!(ws_keys.takes(expect, "status") && !ws_keys.takes(expect, "errors") && !sse_keys.takes(expect, "errors"));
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
    let [_, _, (_, sse_keys), (_, ws_keys), ..] = PROTOCOL_KEYS;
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
    let built_in = ["an `http`", "a `graphql`", "an `sse`", "a `websocket`", "a `grpc`", "a `jsonrpc`"];
    assert_eq!(named[..6], built_in);
    assert_eq!(named[6], "a plugin");
}

#[test]
fn a_websocket_call_succeeds_on_its_101_handshake_a_grpc_one_on_ok_and_the_rest_on_2xx() {
    let success = Protocol::ALL.map(Protocol::success_status);
    let ok = StatusPattern::Class(2);
    assert_eq!(success, [ok, ok, ok, StatusPattern::Code(101), StatusPattern::Grpc(0), ok, ok]);
}

#[test]
fn grpc_names_an_rpc_and_takes_no_http_request_keys_nor_polls() {
    let [.., (grpc, keys), _, _] = PROTOCOL_KEYS;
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

#[test]
fn jsonrpc_takes_its_block_and_expect_error_and_no_method_nor_body() {
    let [.., (jsonrpc, keys), _] = PROTOCOL_KEYS;
    assert_eq!((jsonrpc, Protocol::from_key("jsonrpc")), (Protocol::Jsonrpc, Some(Protocol::Jsonrpc)));
    let (api, expect, call) =
        (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
    assert_eq!(["jsonrpc", "path", "query", "cleanup"].map(|key| keys.takes(api, key)), [true; 4]);
    assert_eq!(["method", "body", "graphql", "exchange"].map(|key| keys.takes(api, key)), [false; 4]);
    assert_eq!(["error", "errors", "messages"].map(|key| keys.takes(expect, key)), [true, false, false]);
    assert_eq!(["body", "poll", "vars"].map(|key| keys.takes(call, key)), [false, true, true]);
    let [(_, http), (_, graphql), ..] = PROTOCOL_KEYS;
    assert!(!http.takes(expect, "error") && !graphql.takes(expect, "error") && !http.takes(api, "jsonrpc"));
    assert_eq!(PROTOCOL_NEEDS[5], (Protocol::Jsonrpc, &["jsonrpc.method"][..]));
    assert_eq!((Protocol::Jsonrpc.success_status(), Protocol::Jsonrpc.stream_shape()), (StatusPattern::Class(2), None));
}

#[test]
fn a_plugin_type_takes_no_request_keys_of_its_own_and_needs_none() {
    let [.., (plugin, keys)] = PROTOCOL_KEYS;
    assert_eq!(plugin, Protocol::Plugin);
    let (api, expect, call) =
        (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect, |keys: &AllowedKeys| keys.call);
    let refused = ["headers", "auth", "body", "path", "method", "query", "graphql", "jsonrpc", "exchange"];
    assert_eq!(refused.map(|key| keys.takes(api, key)), [false; 9], "D1163");
    let taken = ["type", "vars", "timeout", "http", "expect", "save", "saveOn", "effect", "cleanup"];
    assert_eq!(taken.map(|key| keys.takes(api, key)), [true; 9]);
    assert_eq!(
        ["status", "headers", "body", "error", "errors"].map(|key| keys.takes(expect, key)),
        [true, true, true, false, false]
    );
    assert_eq!(
        ["vars", "expect", "headers", "auth", "body"].map(|key| keys.takes(call, key)),
        [true, true, false, false, false]
    );
    assert_eq!(PROTOCOL_NEEDS[6], (Protocol::Plugin, &[][..]), "a missing block is checked by the type's schema");
    assert_eq!((Protocol::Plugin.success_status(), Protocol::Plugin.stream_shape()), (StatusPattern::Class(2), None));
}

#[test]
fn no_type_takes_a_command_steps_checks() {
    let expect = |keys: &AllowedKeys| keys.expect;
    for (protocol, keys) in PROTOCOL_KEYS {
        assert_eq!(["exitCode", "stdout", "stderr"].map(|key| keys.takes(expect, key)), [false; 3], "{protocol:?}");
    }
}

#[test]
fn only_http_and_sse_apis_take_ai_and_expect_ai_and_rate() {
    let (api, expect) = (|keys: &AllowedKeys| keys.api, |keys: &AllowedKeys| keys.expect);
    for (protocol, keys) in PROTOCOL_KEYS {
        let ai_type = matches!(protocol, Protocol::Http | Protocol::Sse);
        let allowed = [keys.takes(api, "ai"), keys.takes(expect, "ai"), keys.takes(expect, "rate")];
        assert_eq!(allowed, [ai_type; 3], "{protocol:?}");
    }
}

#[test]
fn a_written_type_names_a_built_in_type_or_a_plugins() {
    let named = [None, Some("http"), Some("graphql"), Some("grpc"), Some("kv"), Some("plugin")];
    let want = [Protocol::Http, Protocol::Http, Protocol::Graphql, Protocol::Grpc, Protocol::Plugin, Protocol::Plugin];
    assert_eq!(named.map(Protocol::written), want);
}

#[test]
fn an_apis_type_says_which_request_keys_its_item_takes() {
    let keys = ["path", "method", "query"];
    let takes = |protocol: Protocol| keys.map(|key| protocol.takes_api_key(key));
    assert_eq!(takes(Protocol::Http), [true; 3]);
    assert_eq!(takes(Protocol::Graphql), [true, false, true]);
    assert_eq!(takes(Protocol::Websocket), [true, false, true]);
    assert_eq!((takes(Protocol::Grpc), takes(Protocol::Plugin)), ([false; 3], [false; 3]));
    assert!(Protocol::Plugin.takes_api_key("save") && !Protocol::Http.takes_api_key("grpc"));
}
