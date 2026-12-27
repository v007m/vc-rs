//! A call to a server whose reflection the run holds builds no ask (D1806): it renders only its
//! URL to find the slot, so the ask's headers, body and auth are rendered once per server, and
//! its report keeps that URL where `Debug` never shows it (D1807).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use vc_interfaces::{Environment, Secret, Secrets};
use vc_model::{ActionId, AuthDef, AuthId, AuthRef, OwnerKey, VarDefs};
use vc_testkit::{FakeAuth, FakeTransport, Recorded, RecordingTransport, ScriptedRandom};

use super::{V1, failure, file, files, order, reflected, reflection};
use crate::fixture::Fixture;
use crate::{ActionCx, ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts, RunInputs};

/// The names a call reads from [`Counted`]: a header's value, its auth's token and its body's
/// `orderId`.
const NAMES: [&str; 3] = ["HEADER", "AUTH", "ORDER"];

/// An environment that counts each read of [`NAMES`], and answers `ORDER` only while
/// `order_reads` reads have not been made.
struct Counted {
    reads: [AtomicUsize; 3],
    order_reads: usize,
}

impl Counted {
    fn new(order_reads: usize) -> Self {
        Self { reads: Default::default(), order_reads }
    }

    /// The reads of each of [`NAMES`] so far.
    fn reads(&self) -> [usize; 3] {
        self.reads.each_ref().map(|reads| reads.load(Ordering::SeqCst))
    }
}

impl Environment for Counted {
    fn var(&self, name: &str) -> Option<String> {
        let at = NAMES.iter().position(|named| *named == name)?;
        let before = self.reads[at].fetch_add(1, Ordering::SeqCst);
        (name != "ORDER" || before < self.order_reads).then(|| format!("{}-1", name.to_lowercase()))
    }

    fn names(&self) -> Vec<String> {
        NAMES.map(str::to_owned).to_vec()
    }
}

/// A reflected `GetOrder` with the header `x-tenant: ${env.HEADER}`, the `bearer` auth `svc`
/// whose `token` is `${env.AUTH}`, and the body `{orderId: ${env.ORDER}}`.
fn counted() -> (Fixture, ActionId) {
    let (mut fixture, call) = reflected("GetOrder", &json!({ "orderId": "${env.ORDER}" }));
    let id = AuthId::new(fixture.sym("svc"));
    let mut def = AuthDef::new(id, "bearer");
    def.settings = [("token".to_owned(), fixture.value("${env.AUTH}"))].into();
    fixture.program.auth.insert(id, def);
    let headers = fixture.templates(&[("x-tenant", "${env.HEADER}")]);
    let api = fixture.api_mut(call);
    (api.headers, api.auth) = (headers, AuthRef::Use { id, vars: VarDefs::default() });
    (fixture, call)
}

/// Runs `call` `times` times in one run with `env` and `secrets`: each report, the reads of
/// [`NAMES`] after each call, and the sent requests.
async fn run(
    (fixture, call): (Fixture, ActionId),
    (env, secrets): (Arc<Counted>, Secrets),
    times: usize,
) -> (Vec<(ActionReport, [usize; 3])>, Vec<Recorded>) {
    let answer = |request: &vc_model::RenderedRequest| {
        if request.uri.path().ends_with(V1) { reflection(&[files(&[&file()])]) } else { order("o-1") }
    };
    let (transport, recordings) =
        RecordingTransport::new(Arc::new(FakeTransport::new(move |request, _| Ok(answer(request)))));
    let executors = ActionExecutors::standard(PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)));
    let inputs = RunInputs::new(Arc::new(ScriptedRandom::seeded(1)), Arc::clone(&env) as Arc<dyn Environment>);
    let cx = ActionCx::new(Arc::new(fixture.program), Arc::new(executors), inputs.with_secrets(secrets));
    let cx = Arc::new(cx.with_auth(Arc::new(FakeAuth::new(&["bearer"]))));
    let mut reports = Vec::new();
    for _ in 0..times {
        let request =
            ActionRequest { action: call, owner: OwnerKey::Run, cx: Arc::clone(&cx), frame: Frame::default() };
        let report = cx.executors.execute(request).await;
        reports.push((report, env.reads()));
    }
    (reports, recordings.take())
}

#[tokio::test]
async fn only_the_call_that_asks_renders_the_ask_s_headers_body_and_auth() {
    let env = Arc::new(Counted::new(usize::MAX));
    let (reports, sent) = run(counted(), (env, Secrets::new()), 3).await;
    let failures: Vec<_> = reports.iter().map(|(report, _)| failure(report)).collect();
    assert_eq!(failures, [None, None, None]);
    let reads: Vec<[usize; 3]> = reports.iter().map(|(_, reads)| *reads).collect();
    assert_eq!(reads, [[2, 2, 2], [3, 3, 3], [4, 4, 4]], "the ask renders once, each send once");
    let paths: Vec<&str> = sent.iter().map(|recorded| recorded.request.uri.path()).collect();
    let rpc = "/orders.v1.OrderService/GetOrder";
    assert_eq!(paths, [V1, rpc, rpc, rpc]);
    let tenant = |recorded: &Recorded| recorded.request.headers.get("x-tenant").cloned();
    assert_eq!(tenant(&sent[0]), Some(http::HeaderValue::from_static("header-1")), "the ask sends the header");
    let bearer = |recorded: &Recorded| recorded.request.headers.get(http::header::AUTHORIZATION).cloned();
    assert_eq!(bearer(&sent[0]), Some(http::HeaderValue::from_static("Bearer bearer-1")), "and the auth");
}

/// `ORDER` answers three reads: the first call's ask and send, then the second call's send. Were
/// the ask built on every call, the second call would fail at its ask.
#[tokio::test]
async fn a_held_call_renders_its_body_only_to_send_it() {
    let env = Arc::new(Counted::new(3));
    let (reports, sent) = run(counted(), (env, Secrets::new()), 3).await;
    let failures: Vec<_> = reports.iter().map(|(report, _)| failure(report)).collect();
    let unset = ("V5111".to_owned(), "`env.ORDER` is not set".to_owned());
    assert_eq!(failures, [None, None, Some(unset)], "only the third call's own send finds the body unset");
    let paths: Vec<&str> = sent.iter().map(|recorded| recorded.request.uri.path()).collect();
    let rpc = "/orders.v1.OrderService/GetOrder";
    assert_eq!(paths, [V1, rpc, rpc], "no call after the first asks the server again");
}

#[tokio::test]
async fn a_reflected_report_s_debug_never_shows_the_secret_its_url_holds() {
    let (mut fixture, call) = counted();
    fixture.group_mut().base_url = Some(fixture.template("https://h/${secret.TENANT}"));
    let mut secrets = Secrets::new();
    secrets.insert("TENANT", Secret::new("t3nant-q8z"));
    let (reports, _) = run((fixture, call), (Arc::new(Counted::new(usize::MAX)), secrets), 1).await;
    let (report, _) = &reports[0];
    assert_eq!(failure(report), None);
    let url = report.reflected_at.as_ref().map(|at| at.url().to_string());
    assert_eq!(url.as_deref(), Some("https://h/t3nant-q8z/orders.v1.OrderService/GetOrder"));
    let at = format!("{:?}", report.reflected_at);
    assert_eq!(at, "Some(ReflectedAt(••••))");
    assert!(!format!("{report:?}").contains("t3nant-q8z"), "the tenant leaks: {report:?}");
    let body = report.response.as_ref().map(|response| response["body"]["id"].clone());
    assert_eq!(body, Some(json!("o-1")), "the response still decodes");
}
