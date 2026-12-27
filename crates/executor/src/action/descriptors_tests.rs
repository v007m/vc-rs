use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use http::Uri;
use prost_reflect::DescriptorPool;
use tokio::time::Instant;
use vc_model::{Failure, GrpcCall, Program};

use super::{Descriptors, Reflected, prefix, server};
use crate::grpc_fixture::{PROTO, descriptors};

fn program(bytes: Vec<u8>) -> Program {
    let mut program = Program::default();
    drop(program.descriptors.insert(PROTO.to_owned(), bytes));
    program
}

fn call(service: &str, rpc: &str, proto: Option<&str>) -> GrpcCall {
    GrpcCall { service: service.to_owned(), rpc: rpc.to_owned(), proto: proto.map(str::to_owned), kind: None }
}

/// The mock's descriptors, as a pool.
fn pool() -> DescriptorPool {
    DescriptorPool::decode(descriptors().as_slice()).unwrap()
}

/// A pool of one empty file named `name`, told apart from others by that name.
fn named(name: &str) -> DescriptorPool {
    let file = prost_reflect::prost_types::FileDescriptorProto {
        name: Some(name.to_owned()),
        ..prost_reflect::prost_types::FileDescriptorProto::default()
    };
    let mut pool = DescriptorPool::new();
    pool.add_file_descriptor_protos([file]).unwrap();
    pool
}

/// The name of the one file in `pool`.
fn name(pool: Option<&DescriptorPool>) -> Option<String> {
    pool.and_then(|pool| pool.files().next()).map(|file| file.name().to_owned())
}

#[test]
fn a_method_is_found_by_its_proto_service_and_rpc() {
    let decoded = Descriptors::decode(&program(descriptors()));
    let method = decoded.method(&call("orders.v1.OrderService", "GetOrder", Some(PROTO)), None).unwrap();
    assert_eq!(
        (method.input().full_name(), method.output().full_name()),
        ("orders.v1.GetOrderRequest", "orders.v1.Order")
    );
}

#[test]
fn a_method_that_cannot_be_found_says_why() {
    let decoded = Descriptors::decode(&program(descriptors()));
    let cases = [
        (call("orders.v1.OrderService", "GetOrder", None), "the server has not reflected orders.v1.OrderService"),
        (
            call("orders.v1.OrderService", "GetOrder", Some("other.proto")),
            "no descriptors were compiled for other.proto",
        ),
        (
            call("orders.v1.Missing", "GetOrder", Some(PROTO)),
            "unknown service `orders.v1.Missing` in orders/v1/orders.proto",
        ),
        (
            call("orders.v1.OrderService", "ListOrders", Some(PROTO)),
            "unknown rpc `ListOrders` in `orders.v1.OrderService`",
        ),
    ];
    for (named, why) in cases {
        assert_eq!(decoded.method(&named, None).map(|method| method.full_name().to_owned()), Err(why.to_owned()));
    }
}

#[test]
fn descriptors_that_do_not_decode_are_reported_when_used() {
    let decoded = Descriptors::decode(&program(vec![0xFF, 0xFF]));
    let why = decoded.method(&call("orders.v1.OrderService", "GetOrder", Some(PROTO)), None).unwrap_err();
    assert!(why.starts_with("the descriptors of orders/v1/orders.proto do not load: "), "{why}");
    assert_eq!(format!("{decoded:?}"), r#"{"orders/v1/orders.proto"}"#);
}

#[tokio::test]
async fn a_reflected_rpc_is_found_only_in_what_the_server_its_url_names_sent() {
    let mut fixture = crate::fixture::Fixture::new();
    for rpc in ["GetOrder", "WatchOrder"] {
        let id = crate::grpc_fixture::grpc_call(&mut fixture, rpc);
        fixture.api_mut(id).grpc.as_mut().unwrap().proto = None;
    }
    let decoded = Descriptors::decode(&fixture.program);
    assert_eq!(format!("{decoded:?}"), r#"{"orders/v1/orders.proto", "orders.v1.OrderService"}"#);
    assert!(decoded.reflected("orders.v1.Missing").is_none(), "only reflected services have slots");
    let servers = decoded.reflected("orders.v1.OrderService").unwrap();
    assert!(servers.get_or_ask("a.test:80", || async { Ok(pool()) }).await.is_ok());
    let watch = call("orders.v1.OrderService", "WatchOrder", None);
    let at = |url| decoded.method(&watch, Some(&Uri::from_static(url))).map(|method| method.full_name().to_owned());
    assert_eq!(at("grpc://a.test/orders.v1.OrderService/WatchOrder"), Ok("orders.v1.OrderService.WatchOrder".into()));
    let unsent = Err("the server has not reflected orders.v1.OrderService".to_owned());
    assert_eq!(at("grpc://b.test/orders.v1.OrderService/WatchOrder"), unsent);
    assert_eq!(decoded.method(&watch, None).map(|method| method.full_name().to_owned()), unsent);
}

#[tokio::test]
async fn each_server_fills_its_own_slot_and_the_chain_grows_for_a_new_one() {
    let reflected = Reflected::default();
    assert_eq!(name(reflected.get("a.test")), None);
    for server in ["a.test", "b.test", "c.test"] {
        let got = reflected.get_or_ask(server, || async { Ok(named(server)) }).await.unwrap();
        assert_eq!(name(Some(got)), Some(server.to_owned()));
    }
    let again = reflected.get_or_ask("b.test", || async { Ok(named("asked again")) }).await.unwrap();
    assert_eq!(name(Some(again)), Some("b.test".to_owned()), "a filled slot is not asked again");
    let held = ["a.test", "b.test", "c.test", "d.test"].map(|server| name(reflected.get(server)));
    assert_eq!(held, [Some("a.test".into()), Some("b.test".into()), Some("c.test".into()), None]);
}

#[tokio::test]
async fn a_failed_ask_is_not_kept_and_concurrent_asks_of_one_server_share_one() {
    let reflected = Reflected::default();
    let failed = reflected.get_or_ask("a.test", || async { Err(Failure::new("down")) }).await;
    assert_eq!(failed.map(|_| ()).map_err(|failure| failure.message), Err("down".to_owned()));
    assert_eq!(name(reflected.get("a.test")), None);
    let asks = AtomicUsize::new(0);
    let ask = || async {
        asks.fetch_add(1, Ordering::SeqCst);
        tokio::task::yield_now().await;
        Ok(named("a.test"))
    };
    let (first, second) = tokio::join!(reflected.get_or_ask("a.test", ask), reflected.get_or_ask("a.test", ask));
    assert_eq!((name(first.ok()), name(second.ok())), (Some("a.test".into()), Some("a.test".into())));
    assert_eq!(asks.load(Ordering::SeqCst), 1);
}

#[test]
fn a_server_is_its_host_its_effective_port_and_the_path_before_the_rpc() {
    let get = call("orders.v1.OrderService", "GetOrder", None);
    let cases = [
        ("grpc://h:1/orders.v1.OrderService/GetOrder", ("h:1", "")),
        ("https://h/api/orders.v1.OrderService/GetOrder?x=1", ("h:443/api", "/api")),
        ("http://h/elsewhere", ("h:80", "")),
        ("grpc://h/orders.v1.OrderService/GetOrder", ("h:80", "")),
        ("grpcs://h/orders.v1.OrderService/GetOrder", ("h:443", "")),
        ("https://user:pass@h:8443/orders.v1.OrderService/GetOrder", ("h:8443", "")),
        ("ftp://h/orders.v1.OrderService/GetOrder", ("h", "")),
        ("/orders.v1.OrderService/GetOrder", ("", "")),
    ];
    for (url, (named, before)) in cases {
        let url = Uri::from_static(url);
        assert_eq!((server(&url, &get).as_str(), prefix(&url, &get)), (named, before), "{url}");
    }
}

#[test]
fn the_scheme_s_default_port_tells_servers_apart_and_an_explicit_default_port_is_the_same_server() {
    let get = call("orders.v1.OrderService", "GetOrder", None);
    let at = |url: &'static str| server(&Uri::from_static(url), &get);
    assert_ne!(at("http://h/orders.v1.OrderService/GetOrder"), at("https://h/orders.v1.OrderService/GetOrder"));
    assert_eq!(at("https://h/orders.v1.OrderService/GetOrder"), at("https://h:443/orders.v1.OrderService/GetOrder"));
    assert_eq!(at("http://h/orders.v1.OrderService/GetOrder"), at("grpc://h:80/orders.v1.OrderService/GetOrder"));
}

/// What `reflected` gave `server`, asked with `ask`, and how long it took.
async fn timed<F, Fut>(reflected: &Reflected, server: &str, ask: F) -> (Option<String>, Duration)
where
    F: Fn() -> Fut + Sync,
    Fut: Future<Output = Result<DescriptorPool, Failure>> + Send,
{
    let started = Instant::now();
    let got = reflected.get_or_ask(server, ask).await.ok().and_then(|pool| name(Some(pool)));
    (got, started.elapsed())
}

#[tokio::test(start_paused = true)]
async fn a_hung_ask_holds_up_only_calls_to_its_own_server() {
    let reflected = Reflected::default();
    let asks = AtomicUsize::new(0);
    let hung = || async {
        asks.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_secs(60)).await;
        Ok(named("b.test"))
    };
    let quick = || async { Ok(named("c.test")) };
    let (b, again, c) = tokio::join!(timed(&reflected, "b.test", hung), timed(&reflected, "b.test", hung), async {
        let c = timed(&reflected, "c.test", quick).await;
        (c, reflected.get("b.test").is_none())
    });
    let minute = Duration::from_secs(60);
    assert_eq!((b, again), ((Some("b.test".into()), minute), (Some("b.test".into()), minute)));
    assert_eq!(c, ((Some("c.test".into()), Duration::ZERO), true), "c.test answers while b.test hangs");
    assert_eq!(asks.load(Ordering::SeqCst), 1, "the calls to b.test share one ask");
    assert_eq!(name(reflected.get("b.test")), Some("b.test".into()));
}
