//! The device authorization grant against a scripted server.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use vc_interfaces::{
    AuthError, AuthProvider, Browser, BrowserError, DeviceCode, DeviceRefusal, Keychain, Secret, TransportError,
};
use vc_model::{HttpResponse, RenderedRequest};
use vc_testkit::{FakeTransport, MemoryKeychain, RecordingTransport, Recordings, status};

use super::DeviceCodeAuth;
use crate::testing::{answering, field, form, request};

const STARTED: &str = r#"{"device_code":"d3vice-c0de","user_code":"WDJB-MJHT","verification_uri":"https://id.test/device","verification_uri_complete":"https://id.test/device?user_code=WDJB-MJHT","expires_in":600,"interval":2}"#;
const GRANTED: &str = r#"{"access_token":"acc3ss","token_type":"Bearer","expires_in":60,"refresh_token":"r3fresh-d"}"#;

/// Shows codes by sending them on, or with no sender refuses as a host with no terminal does.
#[derive(Default)]
struct Terminal {
    shown: Option<UnboundedSender<DeviceCode>>,
}

impl Terminal {
    /// A terminal, and the codes it shows.
    fn showing() -> (Arc<Self>, UnboundedReceiver<DeviceCode>) {
        let (shown, codes) = unbounded_channel();
        (Arc::new(Self { shown: Some(shown) }), codes)
    }
}

#[async_trait]
impl Browser for Terminal {
    async fn open(&self, _url: &str) -> Result<(), BrowserError> {
        Ok(())
    }

    async fn show_code(&self, code: &DeviceCode) -> Result<(), BrowserError> {
        let shown = self.shown.as_ref().ok_or_else(|| BrowserError::new("no terminal"))?;
        shown.send(code.clone()).map_err(|_| BrowserError::new("gone"))
    }
}

/// A server whose `/device` starts a sign-in and whose `/token` answers `polls` in turn, then
/// the last one again; the refresh grant answers `refresh`.
fn server(
    polls: Vec<Result<HttpResponse, TransportError>>,
    refresh: HttpResponse,
) -> (Arc<RecordingTransport>, Recordings) {
    starting(STARTED.to_owned(), polls, refresh)
}

/// [`server`], with `/device` answering `started`.
fn starting(
    started: String,
    polls: Vec<Result<HttpResponse, TransportError>>,
    refresh: HttpResponse,
) -> (Arc<RecordingTransport>, Recordings) {
    let next = AtomicUsize::new(0);
    let fake = FakeTransport::new(move |sent: &RenderedRequest, _| {
        if sent.uri.path() == "/device" {
            return Ok(answering(200, &started));
        }
        if field(&form(sent), "grant_type") == Some("refresh_token") {
            return Ok(refresh.clone());
        }
        let at = next.fetch_add(1, Ordering::SeqCst);
        polls.get(at).or_else(|| polls.last()).cloned().unwrap_or_else(|| Ok(status(500)))
    });
    let (recording, recordings) = RecordingTransport::new(Arc::new(fake));
    (Arc::new(recording), recordings)
}

fn refused(error: &str) -> HttpResponse {
    answering(400, &json!({"error": error}).to_string())
}

fn settings(extra: &Value) -> Value {
    let mut settings = json!({
        "deviceAuthorizationUrl": "https://id.test/device",
        "tokenUrl": "https://id.test/token",
        "clientId": "tv",
        "scopes": ["openid", "offline_access"],
    });
    settings.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
    settings
}

fn device(
    transport: Arc<RecordingTransport>,
    terminal: &Arc<Terminal>,
    keychain: &Arc<MemoryKeychain>,
) -> DeviceCodeAuth {
    DeviceCodeAuth::new(transport, Arc::clone(terminal) as _, Some(Arc::clone(keychain) as _))
}

#[tokio::test(start_paused = true)]
async fn a_sign_in_shows_the_code_polls_and_keeps_the_refresh_token() {
    let polls = vec![
        Ok(refused("authorization_pending")),
        Ok(refused("slow_down")),
        Ok(status(503)),
        Ok(answering(200, GRANTED)),
    ];
    let (transport, recordings) = server(polls, status(400));
    let ((terminal, mut codes), keychain) = (Terminal::showing(), Arc::new(MemoryKeychain::new()));
    let started = Instant::now();
    let got =
        device(transport, &terminal, &keychain).credentials(&request("oauth2DeviceCode", &settings(&json!({})))).await;
    let got = got.unwrap();
    assert_eq!(got.headers[0].1.expose(), "Bearer acc3ss");
    assert!(got.values().any(|value| value == "r3fresh-d"), "the refresh token is masked too");
    assert_eq!(started.elapsed(), Duration::from_secs(2 + 2 + 7 + 12), "slow_down and a 503 each add 5 s");
    let shown = [codes.try_recv().unwrap()];
    assert_eq!(
        (shown[0].user_code.expose(), shown[0].verification_uri.as_str()),
        ("WDJB-MJHT", "https://id.test/device")
    );
    assert!(!format!("{shown:?}").contains("WDJB"), "Debug hides the code");
    let sent = recordings.take();
    let asked = form(&sent[0].request);
    assert_eq!((field(&asked, "client_id"), field(&asked, "scope")), (Some("tv"), Some("openid offline_access")));
    let polled = form(&sent[1].request);
    assert_eq!(field(&polled, "grant_type"), Some("urn:ietf:params:oauth:grant-type:device_code"));
    assert_eq!(field(&polled, "device_code"), Some("d3vice-c0de"));
    assert_eq!(sent.len(), 5);
    assert_eq!(
        keychain.get("vibranium", "api@tv").unwrap().map(|kept| kept.expose().to_owned()),
        Some("r3fresh-d".into())
    );
}

#[tokio::test(start_paused = true)]
async fn a_denied_or_expired_code_is_v5114_and_a_silent_server_runs_out_of_time() {
    for (answer, reason) in [("access_denied", DeviceRefusal::Denied), ("expired_token", DeviceRefusal::Expired)] {
        let (transport, _) = server(vec![Ok(refused(answer))], status(400));
        let ((terminal, _codes), keychain) = (Terminal::showing(), Arc::new(MemoryKeychain::new()));
        let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
        assert!(matches!(&got, Err(AuthError::Device { reason: found, .. }) if *found == reason), "{got:?}");
        assert_eq!(got.unwrap_err().code().to_string(), "V5114");
    }
    let (transport, recordings) = server(vec![Ok(refused("authorization_pending"))], status(400));
    let ((terminal, _codes), keychain) = (Terminal::showing(), Arc::new(MemoryKeychain::new()));
    let started = Instant::now();
    let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
    assert!(matches!(got, Err(AuthError::Device { reason: DeviceRefusal::Expired, .. })));
    assert!(started.elapsed() <= Duration::from_secs(600), "{:?}", started.elapsed());
    assert_eq!(recordings.take().len(), 1 + 300, "a poll every 2 s for the 600 s the code holds");
}

#[tokio::test(start_paused = true)]
async fn with_no_terminal_it_fails_with_the_help_and_polls_nothing() {
    let (transport, recordings) = server(vec![Ok(answering(200, GRANTED))], status(400));
    let terminal = Arc::new(Terminal::default());
    let keychain = Arc::new(MemoryKeychain::new());
    let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
    let error = got.unwrap_err();
    assert!(matches!(error, AuthError::Device { reason: DeviceRefusal::NoTerminal, .. }));
    assert!(error.help().contains("run once with `vc call` in a terminal"), "{}", error.help());
    let sent = recordings.take();
    assert!(sent.iter().all(|sent| sent.request.uri.path() == "/device"), "no poll");
}

#[tokio::test(start_paused = true)]
async fn a_refresh_token_setting_is_used_alone_and_a_blank_one_is_none() {
    let (transport, recordings) = server(Vec::new(), answering(200, GRANTED));
    let terminal = Arc::new(Terminal::default());
    let keychain = Arc::new(MemoryKeychain::new());
    let auth = device(transport, &terminal, &keychain);
    let got = auth.credentials(&request("x", &settings(&json!({"refreshToken": "ci-r3fresh"})))).await.unwrap();
    assert!(got.values().any(|value| value == "r3fresh-d"));
    let sent = recordings.take();
    assert_eq!(sent.len(), 1);
    assert_eq!(field(&form(&sent[0].request), "refresh_token"), Some("ci-r3fresh"));
    assert!(keychain.get("vibranium", "api@tv").unwrap().is_none(), "a setting's token is not kept");
    let blank = auth.credentials(&request("x", &settings(&json!({"refreshToken": " "})))).await;
    assert!(matches!(blank, Err(AuthError::Device { reason: DeviceRefusal::NoTerminal, .. })), "{blank:?}");
}

#[tokio::test(start_paused = true)]
async fn a_kept_refresh_token_skips_the_sign_in_and_a_refused_one_is_forgotten() {
    let (transport, recordings) = server(Vec::new(), answering(200, GRANTED));
    let terminal = Arc::new(Terminal::default());
    let keychain = Arc::new(MemoryKeychain::new());
    keychain.set("vibranium", "api@tv", &Secret::new("kept-1")).unwrap();
    let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
    assert_eq!(got.unwrap().headers[0].1.expose(), "Bearer acc3ss");
    assert_eq!(recordings.take().len(), 1);
    let (transport, _) = server(Vec::new(), answering(400, r#"{"error":"invalid_grant"}"#));
    let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
    assert!(matches!(got, Err(AuthError::Device { reason: DeviceRefusal::NoTerminal, .. })));
    assert!(keychain.get("vibranium", "api@tv").unwrap().is_none());
}

#[tokio::test(start_paused = true)]
async fn a_user_code_unsafe_to_print_is_v5114_and_never_shown() {
    let started = STARTED.replacen("WDJB-MJHT", "WDJB\\u001b[2J", 1);
    let (transport, recordings) = starting(started, vec![Ok(answering(200, GRANTED))], status(400));
    let ((terminal, mut codes), keychain) = (Terminal::showing(), Arc::new(MemoryKeychain::new()));
    let got = device(transport, &terminal, &keychain).credentials(&request("x", &settings(&json!({})))).await;
    let error = got.unwrap_err();
    assert!(matches!(error, AuthError::Device { reason: DeviceRefusal::UnsafeCode, .. }), "{error:?}");
    assert!(error.help().contains("`user_code`"), "{}", error.help());
    assert!(!error.to_string().contains('\u{1b}'), "{error}");
    assert!(codes.try_recv().is_err(), "the code is never shown");
    assert!(recordings.take().iter().all(|sent| sent.request.uri.path() == "/device"), "no poll");
}
