use bytes::Bytes;
use http::{HeaderMap, StatusCode};
use serde_json::json;
use vc_model::{ConnectionInfo, Exchange, HttpResponse, Protocol, RenderedRequest, Timing};

use super::ProtocolRuntimes;
use crate::Descriptors;
use crate::fixture::Fixture;

#[test]
fn the_standard_runtimes_cover_every_protocol() {
    let runtimes = ProtocolRuntimes::standard();
    assert_eq!(runtimes.protocols(), Protocol::ALL);
    for protocol in Protocol::ALL {
        assert_eq!(runtimes.get(protocol).map(|runtime| runtime.protocol()), Some(protocol));
    }
}

#[test]
fn the_response_is_the_http_runtime_s_view_of_the_exchange_and_a_stream_s_adds_its_messages() {
    let request = RenderedRequest::new(http::Method::GET, "http://x/users/1".parse().unwrap());
    let body = Bytes::from_static(br#"{"id":1}"#);
    let response = HttpResponse {
        status: StatusCode::CREATED,
        headers: HeaderMap::new(),
        body,
        wire_size: 0,
        trailers: HeaderMap::new(),
    };
    let exchange = Exchange {
        request,
        response,
        timing: Timing::default(),
        connection: ConnectionInfo::default(),
        messages: Vec::new(),
    };
    let mut fixture = Fixture::new();
    let call = fixture.call("/users/1");
    let descriptors = Descriptors::default();
    let mut api = fixture.api_mut(call).clone();
    let viewed = ProtocolRuntimes::standard().response((&api, (&descriptors, None)), &exchange).unwrap();
    assert_eq!((&viewed["status"], &viewed["body"]), (&json!(201), &json!({"id": 1})));
    let mut streamed = viewed;
    drop(streamed.as_object_mut().map(|root| root.insert("messages".to_owned(), json!([]))));
    for stream in [Protocol::Sse, Protocol::Websocket] {
        api.protocol = stream;
        let read = ProtocolRuntimes::standard().response((&api, (&descriptors, None)), &exchange);
        assert_eq!(read, Some(streamed.clone()), "{stream:?}");
    }
    assert_eq!(
        ProtocolRuntimes { runtimes: Vec::new(), ..ProtocolRuntimes::standard() }
            .response((&api, (&descriptors, None)), &exchange),
        None
    );
}

#[tokio::test]
async fn a_reflected_grpc_response_is_read_by_what_the_server_its_sent_url_names_reflected() {
    let mut fixture = Fixture::new();
    let call = crate::grpc_fixture::grpc_call(&mut fixture, "GetOrder");
    fixture.program.descriptors.clear();
    fixture.api_mut(call).grpc.as_mut().unwrap().proto = None;
    let api = fixture.api_mut(call).clone();
    let descriptors = Descriptors::decode(&fixture.program);
    let pool = prost_reflect::DescriptorPool::decode(crate::grpc_fixture::descriptors().as_slice()).unwrap();
    let servers = descriptors.reflected("orders.v1.OrderService").unwrap();
    let asked = descriptors.server(&api, &"grpc://a.test/orders.v1.OrderService/GetOrder".parse().unwrap());
    assert!(servers.get_or_ask(&asked, || async { Ok(pool.clone()) }).await.is_ok());
    let mut trailers = HeaderMap::new();
    drop(trailers.insert("grpc-status", http::HeaderValue::from_static("0")));
    let body = Bytes::from_static(&[0, 0, 0, 0, 5, 0x0a, 3, b'o', b'-', b'1']);
    let response = HttpResponse { status: StatusCode::OK, headers: HeaderMap::new(), body, wire_size: 0, trailers };
    let url = |host: &str| format!("grpc://{host}/orders.v1.OrderService/GetOrder").parse::<http::Uri>().unwrap();
    let masked = Exchange {
        request: RenderedRequest::new(http::Method::POST, url("masked.test")),
        response,
        timing: Timing::default(),
        connection: ConnectionInfo::default(),
        messages: Vec::new(),
    };
    let read = |sent: Option<&http::Uri>| {
        ProtocolRuntimes::standard().response((&api, (&descriptors, sent)), &masked).unwrap()["body"].clone()
    };
    let decoded = json!({"id": "o-1", "state": "STATE_UNSPECIFIED", "totalCents": "0"});
    assert_eq!(read(Some(&url("a.test"))), decoded, "read at the URL as sent, not the exchange's masked one");
    let unread = crate::action::request::received(&masked)["body"].clone();
    assert_eq!(read(Some(&url("b.test"))), unread, "another server's answer is left as received");
    assert_eq!(read(None), unread);
}
