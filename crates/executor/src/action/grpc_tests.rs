use std::sync::Arc;

use vc_model::{GrpcCall, OwnerKey, Protocol};
use vc_testkit::{FakeTransport, RecordingTransport};

use crate::fixture::Fixture;
use crate::{ActionExecutors, ActionRequest, Frame, HostLimits, PipelineParts};

#[tokio::test]
async fn a_grpc_call_fails_without_sending_until_its_transport_lands() {
    let mut fixture = Fixture::new();
    let call = fixture.call("/shop.v1.Orders/GetOrder");
    let api = fixture.api_mut(call);
    api.protocol = Protocol::Grpc;
    let grpc = GrpcCall { service: "shop.v1.Orders".to_owned(), rpc: "GetOrder".to_owned(), proto: None, kind: None };
    api.grpc = Some(grpc);
    let (transport, recordings) = RecordingTransport::new(Arc::new(FakeTransport::scripted(Vec::new())));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = fixture.cx(executors);
    let request = ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
    let report = cx.executors.execute(request).await;
    let failure = report.outcome.failure().map(|failure| failure.message.clone());
    assert_eq!(failure.as_deref(), Some("gRPC calls are not sent yet (/shop.v1.Orders/GetOrder)"));
    assert_eq!(recordings.take().len(), 0, "nothing is sent");
}
