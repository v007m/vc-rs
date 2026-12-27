//! A call renders its URL once (D1770): the server its reflection is asked of, the server its
//! rpc is bound to and the URL it is sent to are one, however the URL renders.

use std::sync::Arc;

use serde_json::json;
use vc_model::{OwnerKey, TemplateValue};
use vc_testkit::{FakeTransport, Recorded, RecordingTransport};

use super::{V1, failure, file, files, order, reflected, reflection};
use crate::{ActionExecutors, ActionRequest, Frame, HostLimits, PipelineParts};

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
