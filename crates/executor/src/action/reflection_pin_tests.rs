//! A call renders its URL once (D1770): the server its reflection is asked of, the server its
//! rpc is bound to and the URL it is sent to are one, however the URL renders.

use std::sync::Arc;

use indexmap::IndexMap;
use serde_json::json;
use vc_model::{ActionId, AiFormatName, AiSpec, BodySpec, Method, OwnerKey, PoolBudget, TemplateValue};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::{V1, failure, file, files, order, reflected, reflection};
use crate::action::grpc_wire::unframed;
use crate::ask::Desk;
use crate::fixture::{Fixture, json_response};
use crate::grpc_fixture::descriptors;
use crate::loop_fixture::saying;
use crate::score::{Budget, ModelScoring};
use crate::{ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// How many calls the run makes.
const CALLS: usize = 24;

/// The host of a request.
fn host(recorded: &Recorded) -> String {
    recorded.request.uri.host().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn a_host_drawn_at_random_is_the_one_asked_bound_and_sent_on_every_call() {
    let (mut fixture, call) = reflected("GetOrder", &json!({ "orderId": "o-1" }));
    let regions = TemplateValue::List(vec![fixture.value("eu"), fixture.value("us")]);
    let region = fixture.var("region");
    drop(fixture.group_mut().vars.values.insert(region, regions));
    fixture.group_mut().base_url = Some(fixture.template("http://${var.region | random}.test"));
    let answer = |request: &vc_model::RenderedRequest| {
        let asked = request.uri.path() == V1;
        if asked { reflection(&[files(&[&file()])]) } else { order("o-1") }
    };
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::new(move |request, _| Ok(answer(request)))));
    let cx = fixture.cx(ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8))));
    let mut failures = Vec::new();
    for _ in 0..CALLS {
        let request =
            ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        failures.push(failure(&cx.executors.execute(request).await));
    }
    assert_eq!(failures, vec![None; CALLS], "every call decodes");
    let sent = recordings.take();
    let (asks, rpcs): (Vec<_>, Vec<_>) = sent.iter().partition(|recorded| recorded.request.uri.path() == V1);
    let mut asked: Vec<String> = asks.iter().map(|recorded| host(recorded)).collect();
    let mut sent_to: Vec<String> = rpcs.iter().map(|recorded| host(recorded)).collect();
    assert_eq!(rpcs.len(), CALLS);
    sent_to.sort_unstable();
    sent_to.dedup();
    assert_eq!(sent_to, ["eu.test", "us.test"], "the draws reach both servers");
    asked.sort_unstable();
    assert_eq!(asked, ["eu.test", "us.test"], "each server is asked once, and only those the calls went to");
    for (at, recorded) in sent.iter().enumerate().filter(|(_, recorded)| recorded.request.uri.path() != V1) {
        let before = &sent[..at];
        let was_asked =
            before.iter().any(|earlier| earlier.request.uri.path() == V1 && host(earlier) == host(recorded));
        assert!(was_asked, "call {at} went to {} before that server was asked", host(recorded));
    }
}

#[test]
fn a_request_is_sent_to_the_url_its_call_rendered_once_as_the_grpc_url() {
    let rendered = vc_model::RenderedRequest::new(http::Method::POST, http::Uri::from_static("grpc://drawn.test/x"));
    let pinned = http::Uri::from_static("http://eu.test/api/orders.v1.OrderService/GetOrder?a=1");
    let sent = super::super::sent_to(rendered.clone(), Some(&pinned)).unwrap();
    assert_eq!(sent.uri.to_string(), "grpc://eu.test/api/orders.v1.OrderService/GetOrder?a=1");
    assert_eq!((sent.method, sent.body), (rendered.method.clone(), rendered.body.clone()));
    assert_eq!(super::super::sent_to(rendered, None).unwrap().uri.to_string(), "grpc://drawn.test/x");
}

/// A reflected `GetOrder` whose path starts with `${var.userId}`, a `${fake.string.uuid}`, and
/// whose body sends `order` as `orderId`; with `asks`, its query's `q` is `${var.greeting}`,
/// `Hello there` paraphrased by `users#n1`, an `openai-chat` api, and the call is marked `asks`.
fn drawing(order: &str, asks: bool) -> (Fixture, ActionId) {
    let (mut fixture, call) = reflected("GetOrder", &json!({ "orderId": order }));
    let rewriter = fixture.call("/v1/rewrite");
    let messages = [("model", fixture.value("rw")), ("messages", fixture.value("${prompt.messages}"))];
    let api = fixture.api_mut(rewriter);
    api.method = Method::Post;
    api.ai = Some(AiSpec { format: AiFormatName::OpenaiChat, price: None, paths: None, plugin: None });
    api.body = BodySpec::Json(TemplateValue::Map(messages.map(|(key, value)| (key.to_owned(), value)).into()));
    let path = fixture.template("/${var.userId}/orders.v1.OrderService/GetOrder");
    let query = if asks { fixture.templates(&[("q", "${var.greeting}")]) } else { IndexMap::new() };
    let vars = fixture.vars(&[
        ("userId", "${fake.string.uuid}"),
        ("greeting", "${var.name | paraphrase('users#n1', 2)}"),
        ("name", "Hello there"),
    ]);
    let api = fixture.api_mut(call);
    (api.path, api.query) = (path, query);
    let action = fixture.action_mut(call);
    (action.vars.values, action.asks) = (vars, asks);
    (fixture, call)
}

/// Runs the call once: the rewriter answers five rewrites `Hi <n>`, the server its reflection,
/// and the rpc the order `o-1`.
async fn drawn((fixture, call): (Fixture, ActionId)) -> (ActionReport, Vec<Recorded>) {
    let answer = |request: &vc_model::RenderedRequest| {
        let path = request.uri.path();
        if path.ends_with("/v1/rewrite") {
            let tags: Vec<String> = (1..=5).map(|n| format!("<r{n}>Hi {n}</r{n}>")).collect();
            json_response(200, &saying(&tags.concat()))
        } else if path.ends_with(V1) {
            reflection(&[files(&[&file()])])
        } else {
            order("o-1")
        }
    };
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::new(move |request, _| Ok(answer(request)))));
    let budget = Budget::paraphrase(PoolBudget { cost: None, calls: 10 });
    let scoring = ModelScoring::standard().with_paraphrase(budget, Desk::spawn());
    let parts = PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)).with_models(scoring);
    let cx = fixture.cx(ActionExecutors::standard(parts));
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    (cx.executors.execute(request).await, recordings.take())
}

/// The `orderId` the rpc `recorded` sent.
fn order_id(recorded: &Recorded) -> String {
    let pool = prost_reflect::DescriptorPool::decode(descriptors().as_slice()).unwrap();
    let input = pool.get_message_by_name("orders.v1.GetOrderRequest").unwrap();
    let frames = unframed(&recorded.request.body).unwrap();
    let message = prost_reflect::DynamicMessage::decode(input, frames[0]).unwrap();
    serde_json::to_value(&message).unwrap()["orderId"].as_str().unwrap_or_default().to_owned()
}

#[tokio::test]
async fn an_asking_call_asks_binds_and_sends_the_answered_url_with_the_fake_its_body_sends() {
    let (report, sent) = drawn(drawing("${var.userId}", true)).await;
    assert_eq!(failure(&report), None);
    let paths: Vec<&str> = sent.iter().map(|recorded| recorded.request.uri.path()).collect();
    assert_eq!(paths.len(), 3, "the rewriter, the reflection and the rpc: {paths:?}");
    let user = order_id(&sent[2]);
    assert_eq!(user.len(), 36, "a uuid: {user}");
    assert_eq!(sent[0].request.uri.to_string(), "http://api.test/v1/rewrite");
    let asked = format!("grpc://api.test/{user}/grpc.reflection.v1.ServerReflection/ServerReflectionInfo");
    assert_eq!(sent[1].request.uri.to_string(), asked, "the server at the answered URL is asked");
    let called = format!("grpc://api.test/{user}/orders.v1.OrderService/GetOrder?q=Hi%202");
    assert_eq!(sent[2].request.uri.to_string(), called, "the rpc goes to the answered URL");
    let reflected_at = report.reflected_at.as_ref().map(|at| at.url().to_string());
    let pinned = format!("http://api.test/{user}/orders.v1.OrderService/GetOrder?q=Hi%202");
    assert_eq!(reflected_at, Some(pinned), "the report keeps the URL the call was bound at");
}

#[tokio::test]
async fn a_call_that_does_not_ask_sends_its_url_with_the_fake_its_body_sends() {
    let (report, sent) = drawn(drawing("${var.userId}", false)).await;
    assert_eq!(failure(&report), None);
    assert_eq!(sent.len(), 2, "the reflection and the rpc");
    let user = order_id(&sent[1]);
    assert_eq!(user.len(), 36, "a uuid: {user}");
    let asked = format!("grpc://api.test/{user}/grpc.reflection.v1.ServerReflection/ServerReflectionInfo");
    assert_eq!(sent[0].request.uri.to_string(), asked);
    assert_eq!(sent[1].request.uri.to_string(), format!("grpc://api.test/{user}/orders.v1.OrderService/GetOrder"));
    assert_eq!(report.fakes.get("userId"), Some(&json!(user)), "the frame keeps the draw the call sent");
}

#[tokio::test]
async fn a_reflected_call_whose_body_asks_sends_the_answer_on_its_first_call() {
    let (report, sent) = drawn(drawing("${var.greeting}", true)).await;
    assert_eq!(failure(&report), None);
    let paths: Vec<&str> = sent.iter().map(|recorded| recorded.request.uri.path()).collect();
    assert_eq!(paths.len(), 3, "the rewriter, the reflection and the rpc: {paths:?}");
    assert!(paths[0].ends_with("/v1/rewrite") && paths[1].ends_with(V1), "{paths:?}");
    assert_eq!(order_id(&sent[2]), "Hi 2");
    assert_eq!(report.asked.len(), 1, "one rewrite, asked once");
}

/// Runs each of `calls` `times` times in one run, without a rewriter; the sent requests, and how
/// many servers hold a reflection slot for the service.
async fn repeated(fixture: Fixture, calls: &[ActionId], times: usize) -> (Vec<Recorded>, usize) {
    let answer = |request: &vc_model::RenderedRequest| {
        if request.uri.path().ends_with(V1) { reflection(&[files(&[&file()])]) } else { order("o-1") }
    };
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::new(move |request, _| Ok(answer(request)))));
    let cx = fixture.cx(ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8))));
    for &action in calls {
        for _ in 0..times {
            let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
            assert_eq!(failure(&cx.executors.execute(request).await), None);
        }
    }
    let slots =
        cx.descriptors().reflected("orders.v1.OrderService").map_or(0, crate::action::descriptors::Reflected::servers);
    (recordings.take(), slots)
}

#[tokio::test]
async fn calls_whose_written_prefix_draws_a_fake_each_time_share_one_ask_and_one_slot() {
    let (fixture, call) = drawing("${var.userId}", false);
    let (sent, slots) = repeated(fixture, &[call], 50).await;
    let (asks, rpcs): (Vec<_>, Vec<_>) = sent.iter().partition(|recorded| recorded.request.uri.path().ends_with(V1));
    assert_eq!((asks.len(), slots, rpcs.len()), (1, 1, 50));
    let mut users: Vec<String> = rpcs.iter().map(|recorded| order_id(recorded)).collect();
    users.sort_unstable();
    users.dedup();
    assert!(users.len() > 1, "the calls draw other users: {users:?}");
    for recorded in rpcs {
        let path = format!("/{}/orders.v1.OrderService/GetOrder", order_id(recorded));
        assert_eq!(recorded.request.uri.path(), path);
    }
}

#[tokio::test]
async fn apis_with_two_written_prefixes_are_two_servers() {
    let (mut fixture, first) = reflected("GetOrder", &json!({ "orderId": "o-1" }));
    let second = crate::grpc_fixture::grpc_call(&mut fixture, "GetOrder");
    fixture.program.descriptors.clear();
    for (call, path) in [(first, "/a/orders.v1.OrderService/GetOrder"), (second, "/b/orders.v1.OrderService/GetOrder")]
    {
        let template = fixture.template(path);
        let api = fixture.api_mut(call);
        (api.grpc.as_mut().unwrap().proto, api.path) = (None, template);
    }
    let (sent, slots) = repeated(fixture, &[first, second], 2).await;
    let asked: Vec<&str> =
        sent.iter().map(|recorded| recorded.request.uri.path()).filter(|path| path.ends_with(V1)).collect();
    assert_eq!(asked, [format!("/a{V1}"), format!("/b{V1}")]);
    assert_eq!(slots, 2);
}
