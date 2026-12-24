//! An auth that takes another auth's token: the source is fetched first, through the cache,
//! its token goes in the setting, and both tokens are masked.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use http::header::AUTHORIZATION;
use vc_diagnostics::Code;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Credentials};
use vc_model::{ActionId, AuthDef, AuthId, AuthRef, OwnerKey, VarDefs};
use vc_testkit::{FakeTransport, RecordingTransport, Recordings, status};

use crate::fixture::{self, Fixture};
use crate::{ActionCx, ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

/// `user` issues `user-<n>`, good for a minute, or a query key when its kind is `apiKey`;
/// any auth given a `subjectToken` trades it for `traded-<subject>`.
#[derive(Default)]
struct Exchanger {
    fetched: AtomicUsize,
}

#[async_trait]
impl AuthProvider for Exchanger {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let n = self.fetched.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(subject) = request.text("subjectToken") {
            return Ok(Credentials::header("authorization", format!("Bearer traded-{subject}")));
        }
        if request.kind == "apiKey" {
            return Ok(Credentials::query("key", format!("user-{n}")));
        }
        Ok(Credentials::header("authorization", format!("Bearer user-{n}")).expiring(Some(Duration::from_secs(60))))
    }
}

fn uses(id: AuthId) -> AuthRef {
    AuthRef::Use { id, vars: VarDefs::default() }
}

/// A call through `svc`, which takes its `subjectToken` from `user` of `kind`.
fn traded(kind: &str) -> (Fixture, ActionId) {
    let mut fixture = Fixture::new();
    let user = AuthId::new(fixture.sym("user"));
    fixture.program.auth.insert(user, AuthDef::new(user, kind));
    let svc = AuthId::new(fixture.sym("svc"));
    let mut def = AuthDef::new(svc, "oauth2TokenExchange");
    def.token_from = [("subjectToken".to_owned(), uses(user))].into();
    fixture.program.auth.insert(svc, def);
    let call = fixture.call("/orders");
    fixture.api_mut(call).auth = uses(svc);
    (fixture, call)
}

fn context(fixture: Fixture, provider: Arc<Exchanger>, answers: usize) -> (Arc<ActionCx>, Recordings) {
    let fake = FakeTransport::scripted((0..answers).map(|_| Ok(status(200))).collect());
    let (transport, recordings) = RecordingTransport::new(Arc::new(fake));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let cx = ActionCx::new(Arc::new(fixture.program), Arc::new(executors), fixture::inputs(&[]));
    (Arc::new(cx.with_auth(provider)), recordings)
}

async fn run(cx: &Arc<ActionCx>, action: ActionId) -> ActionReport {
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

#[tokio::test]
async fn the_source_token_is_traded_once_for_the_run_and_masked() {
    let (fixture, call) = traded("bearer");
    let exchanger = Arc::new(Exchanger::default());
    let (cx, recordings) = context(fixture, Arc::clone(&exchanger), 2);
    assert!(run(&cx, call).await.outcome.failure().is_none());
    assert!(run(&cx, call).await.outcome.failure().is_none());
    let sent: Vec<_> = recordings.take().iter().map(|sent| sent.request.headers.get(AUTHORIZATION).cloned()).collect();
    assert_eq!(sent, [Some("Bearer traded-user-1".parse().unwrap()), Some("Bearer traded-user-1".parse().unwrap())]);
    assert_eq!(exchanger.fetched.load(Ordering::SeqCst), 2, "one fetch each for user and svc");
    let masked = cx.redactor.masked_text("saw user-1 and traded-user-1").await;
    assert!(!masked.contains("user-1"), "{masked}");
}

#[tokio::test]
async fn a_source_with_no_bearer_token_fails_the_call() {
    let (fixture, call) = traded("apiKey");
    let (cx, recordings) = context(fixture, Arc::new(Exchanger::default()), 1);
    let report = run(&cx, call).await;
    let failure = report.outcome.failure().unwrap();
    assert_eq!(failure.code, Some(Code::V5114.to_string()), "{failure:?}");
    assert!(failure.message.contains("token in an `authorization` header"), "{}", failure.message);
    assert!(recordings.take().is_empty(), "nothing is sent");
}
