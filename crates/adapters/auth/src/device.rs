//! `oauth2DeviceCode`: the device authorization grant (RFC 8628). A `refreshToken` setting is
//! used alone; else the keychain's refresh token; else a sign-in with a code shown to the
//! person at the terminal, polling the token endpoint until they approve it (D1538–D1541).

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::time::Instant;
use vc_interfaces::{
    AuthError, AuthProvider, AuthRequest, Browser, Credentials, DeviceCode, DeviceRefusal, Keychain, Secret, Transport,
};
use zeroize::Zeroizing;

use crate::kept::Kept;
use crate::token::{Answered, Token, TokenEndpoint, required, scopes};

/// The grant type a device code is polled with (RFC 8628 section 3.4).
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// The wait between polls when the server gives none, and the least one it may ask for.
const INTERVAL: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(1));

/// What `slow_down`, a 429, a 5xx or a network failure adds to the wait (section 3.5).
const SLOW_DOWN: Duration = Duration::from_secs(5);

/// The longest a sign-in waits, and how long when the server says nothing.
const LIFETIME: (Duration, Duration) = (Duration::from_mins(15), Duration::from_mins(10));

/// The `oauth2DeviceCode` type.
pub struct DeviceCodeAuth {
    endpoint: TokenEndpoint,
    browser: Arc<dyn Browser>,
    kept: Kept,
}

impl DeviceCodeAuth {
    /// The type, posting through `transport`, showing codes through `browser` and keeping
    /// refresh tokens in `keychain` when there is one.
    pub fn new(transport: Arc<dyn Transport>, browser: Arc<dyn Browser>, keychain: Option<Arc<dyn Keychain>>) -> Self {
        Self { endpoint: TokenEndpoint::new(transport), browser, kept: Kept::new(keychain) }
    }

    /// This type, posting through `endpoint`, which signs each `clientAssertion`.
    #[must_use]
    pub(crate) fn posting(self, endpoint: TokenEndpoint) -> Self {
        Self { endpoint, ..self }
    }

    /// The token from a `refreshToken` setting that renders to text other than blank.
    async fn setting_token(&self, request: &AuthRequest) -> Option<Result<Credentials, AuthError>> {
        let refresh = request.text("refreshToken").filter(|token| !token.trim().is_empty())?;
        let mut grant = vec![("grant_type", "refresh_token"), ("refresh_token", refresh)];
        let scope = scopes(request);
        grant.extend(scope.as_deref().map(|scope| ("scope", scope)));
        Some(self.endpoint.token(request, &grant).await.map(Token::hiding_refresh))
    }

    /// A sign-in: the code shown, then the token endpoint polled until it gives a token. A
    /// missing `tokenUrl` fails before any code is shown.
    async fn signed_in(&self, request: &AuthRequest) -> Result<Token, AuthError> {
        required(request, "tokenUrl")?;
        let scope = scopes(request);
        let fields: Vec<(&str, &str)> = scope.as_deref().map(|scope| ("scope", scope)).into_iter().collect();
        let answered = self.endpoint.form(request, "deviceAuthorizationUrl", &fields).await?;
        let started = Started::read(request, &answered)?;
        let refused = |reason| AuthError::Device { auth: request.auth.clone(), reason };
        if !started.code.showable() {
            return Err(refused(DeviceRefusal::UnsafeCode));
        }
        self.browser.show_code(&started.code).await.map_err(|_| refused(DeviceRefusal::NoTerminal))?;
        self.poll(request, &started).await
    }

    /// Polls for the token until the person approves, denies or the code expires.
    async fn poll(&self, request: &AuthRequest, started: &Started) -> Result<Token, AuthError> {
        let device = |reason| AuthError::Device { auth: request.auth.clone(), reason };
        let grant = [("grant_type", GRANT), ("device_code", started.device_code.as_str())];
        let deadline = Instant::now() + started.code.expires_in;
        let mut interval = started.interval;
        loop {
            if Instant::now() + interval > deadline {
                return Err(device(DeviceRefusal::Expired));
            }
            tokio::time::sleep(interval).await;
            match Poll::of(request, self.endpoint.form(request, "tokenUrl", &grant).await) {
                Poll::Token(token) => return Ok(token),
                Poll::Pending => {}
                Poll::SlowDown => interval += SLOW_DOWN,
                Poll::Refused(reason) => return Err(device(reason)),
                Poll::Failed(error) => return Err(error),
            }
        }
    }
}

/// A sign-in the server started (RFC 8628 section 3.2).
struct Started {
    device_code: Zeroizing<String>,
    code: DeviceCode,
    interval: Duration,
}

impl Started {
    fn read(request: &AuthRequest, answered: &Answered) -> Result<Self, AuthError> {
        let malformed =
            |missing: &str| AuthError::Malformed { auth: request.auth.clone(), missing: missing.to_owned() };
        let body = answered.json(request)?;
        let text = |name: &str| body.get(name).and_then(Value::as_str).ok_or_else(|| malformed(name));
        let secs = |name: &str| body.get(name).and_then(Value::as_u64).map(Duration::from_secs);
        let device_code = Zeroizing::new(text("device_code")?.to_owned());
        let expires_in = secs("expires_in").unwrap_or(LIFETIME.1).min(LIFETIME.0);
        let mut code =
            DeviceCode::new(&request.auth, Secret::new(text("user_code")?), (text("verification_uri")?, expires_in));
        if let Ok(complete) = text("verification_uri_complete") {
            code = code.completed_at(complete);
        }
        let interval = secs("interval").unwrap_or(INTERVAL.0).max(INTERVAL.1);
        Ok(Self { device_code, code, interval })
    }
}

/// What one poll of the token endpoint says.
enum Poll {
    Token(Token),
    Pending,
    SlowDown,
    Refused(DeviceRefusal),
    Failed(AuthError),
}

impl Poll {
    fn of(request: &AuthRequest, answered: Result<Answered, AuthError>) -> Self {
        let answered = match answered {
            Ok(answered) => answered,
            Err(AuthError::Unreachable { .. }) => return Self::SlowDown,
            Err(error) => return Self::Failed(error),
        };
        if answered.busy() {
            return Self::SlowDown;
        }
        match answered.error() {
            Some("authorization_pending") => Self::Pending,
            Some("slow_down") => Self::SlowDown,
            Some("access_denied") => Self::Refused(DeviceRefusal::Denied),
            Some("expired_token") => Self::Refused(DeviceRefusal::Expired),
            _ => answered.token(request).map_or_else(Self::Failed, Self::Token),
        }
    }
}

#[async_trait]
impl AuthProvider for DeviceCodeAuth {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        if let Some(credentials) = self.setting_token(request).await {
            return credentials;
        }
        let account = Kept::account(request)?;
        if let Some(credentials) = self.kept.refreshed(&self.endpoint, (request, &account)).await? {
            return Ok(credentials);
        }
        let token = self.signed_in(request).await?;
        self.kept.keep(&account, token.refresh.as_deref());
        Ok(token.hiding_refresh())
    }
}

#[cfg(test)]
#[path = "device_tests.rs"]
mod tests;
