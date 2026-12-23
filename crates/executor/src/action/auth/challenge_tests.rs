//! The challenge handshake (D1533, D1534) with a fake signer whose challenges are
//! `www-authenticate: Fake <nonce>[ stale]` and whose answers are `authorization: answer <nonce>
//! <count>`, against a scripted server.

use std::sync::Arc;

use async_trait::async_trait;
use http::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use http::{HeaderMap, HeaderValue};
use indexmap::IndexMap;
use vc_diagnostics::Code;
use vc_interfaces::{
    AuthError, AuthProvider, AuthRequest, Challenge, Clock, Credentials, RequestSigner, Secret, Signer, Signing,
};
use vc_model::{AuthDef, AuthId, AuthRef, Date, HttpResponse, HttpRetry, OwnerKey, RenderedRequest, VarDefs};
use vc_testkit::{FakeTransport, RecordingTransport, Recordings, status};

use crate::fixture::{self, Fixture};
use crate::{ActionCx, ActionExecutors, ActionReport, ActionRequest, Frame, HostLimits, PipelineParts};

struct Fake;

impl RequestSigner for Fake {
    fn sign(&self, mut request: RenderedRequest, at: &Signing) -> Result<RenderedRequest, AuthError> {
        let Some(nonce) = &at.nonce else { return Ok(request) };
        let value = format!("answer {} {}", nonce.challenge.nonce, nonce.count);
        request.headers.insert(AUTHORIZATION, HeaderValue::try_from(value).unwrap_or(HeaderValue::from_static("x")));
        Ok(request)
    }

    fn challenge(&self, headers: &HeaderMap) -> Option<Result<Challenge, AuthError>> {
        let value = headers.get(WWW_AUTHENTICATE)?.to_str().ok()?.strip_prefix("Fake ")?;
        if value == "sha-1" {
            return Some(Err(AuthError::Challenge { auth: "svc".into(), reason: "the server offers SHA-1".into() }));
        }
        let (nonce, stale) = value.split_once(' ').map_or((value, false), |(nonce, _)| (nonce, true));
        let mut challenge = Challenge::new("r", nonce, "MD5");
        challenge.stale = stale;
        Some(Ok(challenge))
    }

    fn renewed(&self, headers: &HeaderMap, held: &Challenge) -> Option<Challenge> {
        let next = headers.get("authentication-info")?.to_str().ok()?.strip_prefix("nextnonce=")?;
        let mut renewed = held.clone();
        renewed.nonce = next.to_owned();
        Some(renewed)
    }
}

struct Provider;

#[async_trait]
impl AuthProvider for Provider {
    async fn credentials(&self, _request: &AuthRequest) -> Result<Credentials, AuthError> {
        Ok(Credentials::signed(Signer::new(Arc::new(Fake), vec![Secret::new("lovelace")])))
    }

    fn signs(&self, _request: &AuthRequest) -> bool {
        true
    }
}

struct Fixed;

impl Clock for Fixed {
    fn today(&self) -> Date {
        Date::UNIX_EPOCH
    }

    fn now_ms(&self) -> u64 {
        1000
    }
}

fn challenged(nonce: &str) -> HttpResponse {
    let mut response = status(401);
    response.headers.insert(WWW_AUTHENTICATE, HeaderValue::try_from(format!("Fake {nonce}")).unwrap());
    response
}

/// Two calls to the same origin over a server answering `answers` in turn, with `http.retry`
/// allowing `retries` more attempts on a 503.
fn calls(answers: Vec<HttpResponse>, retries: u32) -> (Arc<ActionCx>, [vc_model::ActionId; 2], Recordings) {
    over(["/a", "/b"], FakeTransport::scripted(answers.into_iter().map(Ok).collect()), retries)
}

/// Calls to `paths` on the same origin over `server`, with `http.retry` allowing `retries` more
/// attempts on a 503.
fn over(paths: [&str; 2], server: FakeTransport, retries: u32) -> (Arc<ActionCx>, [vc_model::ActionId; 2], Recordings) {
    let mut fixture = Fixture::new();
    let id = AuthId::new(fixture.sym("svc"));
    fixture.program.auth.insert(id, AuthDef::new(id, "digest"));
    let calls = paths.map(|path| fixture.call(path));
    for call in calls {
        let api = fixture.api_mut(call);
        api.auth = AuthRef::Use { id, vars: VarDefs { values: IndexMap::new(), ..VarDefs::default() } };
        api.http_retry = Some(HttpRetry { attempts: retries, jitter: false, ..HttpRetry::default() });
    }
    let (transport, recordings) = RecordingTransport::new(Arc::new(server));
    let parts = PipelineParts::new(Arc::new(transport), HostLimits::spawn(8)).with_clock(Arc::new(Fixed));
    let executors = Arc::new(ActionExecutors::standard(parts));
    let cx = ActionCx::new(Arc::new(fixture.program), executors, fixture::inputs(&[])).with_auth(Arc::new(Provider));
    (Arc::new(cx), calls, recordings)
}

async fn run(cx: &Arc<ActionCx>, action: vc_model::ActionId) -> ActionReport {
    let request = ActionRequest { action, owner: OwnerKey::Run, cx: Arc::clone(cx), frame: Frame::default() };
    cx.executors.execute(request).await
}

/// What each request sent carried in `authorization`, and the status each got.
fn sent(recordings: &Recordings) -> Vec<(Option<String>, u16)> {
    let header = |sent: &vc_testkit::Recorded| {
        sent.request.headers.get(AUTHORIZATION).and_then(|value| value.to_str().ok()).map(str::to_owned)
    };
    let code =
        |sent: &vc_testkit::Recorded| sent.outcome.as_ref().map_or(0, |exchange| exchange.response.status.as_u16());
    recordings.take().iter().map(|sent| (header(sent), code(sent))).collect()
}

#[expect(clippy::unnecessary_wraps, reason = "it stands beside `None` in the expected lists")]
fn answer(nonce: &str, count: u32) -> Option<String> {
    Some(format!("answer {nonce} {count}"))
}

#[tokio::test]
async fn a_challenge_is_answered_at_once_and_the_next_call_answers_up_front() {
    let (cx, [first, second], recordings) = calls(vec![challenged("n1"), status(200), status(200)], 0);
    assert!(run(&cx, first).await.outcome.failure().is_none());
    assert!(run(&cx, second).await.outcome.failure().is_none());
    assert_eq!(sent(&recordings), [(None, 401), (answer("n1", 1), 200), (answer("n1", 2), 200)]);
}

#[tokio::test]
async fn a_wrong_password_costs_exactly_two_requests_and_ends_in_the_servers_401() {
    let (cx, [first, _], recordings) = calls(vec![challenged("n1"), challenged("n2"), status(200)], 3);
    let report = run(&cx, first).await;
    assert_eq!(sent(&recordings), [(None, 401), (answer("n1", 1), 401)]);
    let failure = report.outcome.failure().map(|failure| failure.message.clone()).unwrap_or_default();
    assert!(failure.contains("401"), "the test sees the server's final 401: {failure}");
}

#[tokio::test]
async fn a_stale_nonce_is_answered_once_more_with_the_count_from_one() {
    let (cx, [first, _], recordings) = calls(vec![challenged("n1"), challenged("n2 stale"), status(200)], 0);
    assert!(run(&cx, first).await.outcome.failure().is_none());
    assert_eq!(sent(&recordings), [(None, 401), (answer("n1", 1), 401), (answer("n2", 1), 200)]);
}

#[tokio::test]
async fn a_next_nonce_on_any_response_replaces_the_held_one() {
    let mut next = status(200);
    next.headers.insert("authentication-info", HeaderValue::from_static("nextnonce=n9"));
    let (cx, [first, second], recordings) = calls(vec![challenged("n1"), next, status(200)], 0);
    assert!(run(&cx, first).await.outcome.failure().is_none());
    assert!(run(&cx, second).await.outcome.failure().is_none());
    assert_eq!(sent(&recordings), [(None, 401), (answer("n1", 1), 200), (answer("n9", 1), 200)]);
}

#[tokio::test]
async fn the_handshake_leaves_the_http_retry_budget_whole() {
    let (cx, [first, _], recordings) = calls(vec![challenged("n1"), status(503), status(200)], 1);
    assert!(run(&cx, first).await.outcome.failure().is_none());
    assert_eq!(sent(&recordings), [(None, 401), (answer("n1", 1), 503), (answer("n1", 2), 200)]);
}

/// A server whose `/admin` offers only SHA-1, which nothing answers, and whose other paths
/// challenge an unanswered request with `n1` and pass an answered one.
fn sha1_admin() -> FakeTransport {
    FakeTransport::new(|request, _| {
        if request.uri.path() == "/admin" {
            return Ok(challenged("sha-1"));
        }
        Ok(if request.headers.contains_key(AUTHORIZATION) { status(200) } else { challenged("n1") })
    })
}

fn v5114(report: &ActionReport) -> bool {
    report.outcome.failure().and_then(|failure| failure.code.clone()) == Some(Code::V5114.to_string())
}

#[tokio::test]
async fn a_challenge_nothing_can_answer_fails_only_the_call_that_got_it() {
    let (cx, [admin, api], recordings) = over(["/admin", "/api"], sha1_admin(), 0);
    let report = run(&cx, admin).await;
    assert!(v5114(&report), "{report:?}");
    let failure = report.outcome.failure().map(|failure| failure.message.clone()).unwrap_or_default();
    assert!(failure.contains("the server offers SHA-1"), "{failure}");
    let again = run(&cx, api).await;
    assert!(again.outcome.failure().is_none(), "the refusal is not kept for the origin: {again:?}");
    assert_eq!(sent(&recordings), [(None, 401), (None, 401), (answer("n1", 1), 200)]);
}

#[tokio::test]
async fn concurrent_refusals_never_fail_the_calls_their_origin_can_answer() {
    let (cx, [admin, api], _recordings) = over(["/admin", "/api"], sha1_admin(), 0);
    assert!(v5114(&run(&cx, admin).await));
    let mut runs = tokio::task::JoinSet::new();
    for turn in 0..16 {
        let (cx, call) = (Arc::clone(&cx), if turn % 2 == 0 { admin } else { api });
        runs.spawn(async move { (call == admin, run(&cx, call).await) });
    }
    for (refused, report) in runs.join_all().await {
        if refused {
            assert!(v5114(&report), "{report:?}");
        } else {
            assert!(report.outcome.failure().is_none(), "{report:?}");
        }
    }
}

#[tokio::test]
async fn concurrent_calls_get_distinct_counts() {
    let answers = std::iter::once(challenged("n1")).chain(std::iter::repeat_with(|| status(200)).take(9)).collect();
    let (cx, [first, second], recordings) = calls(answers, 0);
    assert!(run(&cx, first).await.outcome.failure().is_none());
    let mut runs = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let cx = Arc::clone(&cx);
        runs.spawn(async move { run(&cx, second).await.outcome.failure().is_none() });
    }
    assert!(runs.join_all().await.into_iter().all(|passed| passed));
    let mut counts: Vec<String> = sent(&recordings).into_iter().filter_map(|(header, _)| header).collect();
    counts.sort();
    counts.dedup();
    assert_eq!(counts.len(), 9, "{counts:?}");
}
