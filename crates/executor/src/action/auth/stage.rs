//! The auth layer of the pipeline (D141): it sits inside the retry, so every attempt puts the
//! current credentials on the request, and a `refreshOn` response drops them before the retry.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use http::header::{AUTHORIZATION, COOKIE};
use http::{HeaderName, HeaderValue, Uri};
use serde_json::Value;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Credentials, NonceUse, Secret, TransportError};
use vc_model::{RenderedRequest, StatusPattern};

use super::{Lease, Prepared, TokenCache};
use crate::action::request;
use crate::{Attempted, Redactor, RequestStage, RetryPolicy};

/// Puts the credentials of one auth on each request, fetching them through the run's
/// [`TokenCache`] under the call's [`Lease`]; whatever it fetches is masked from then on.
pub struct AuthStage {
    prepared: Prepared,
    tokens: Arc<TokenCache>,
    lease: Arc<Lease>,
    provider: Arc<dyn AuthProvider>,
    redactor: Arc<Redactor>,
}

impl fmt::Debug for AuthStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthStage").field("auth", &self.prepared.request).finish_non_exhaustive()
    }
}

impl AuthStage {
    pub fn new(
        prepared: Prepared,
        (tokens, lease): (Arc<TokenCache>, Arc<Lease>),
        (provider, redactor): (Arc<dyn AuthProvider>, Arc<Redactor>),
    ) -> Self {
        Self { prepared, tokens, lease, provider, redactor }
    }

    /// The definition's ID.
    pub fn name(&self) -> &str {
        &self.prepared.request.auth
    }

    /// The auth type, as written.
    pub fn kind(&self) -> &str {
        &self.prepared.request.kind
    }

    /// The next use of the challenge held for this auth at `origin`, or why the challenge this
    /// call got cannot be answered.
    pub fn nonce_use(&self, origin: &str) -> Option<Result<NonceUse, AuthError>> {
        if let Some(refused) = self.lease.refused() {
            return Some(Err(refused));
        }
        self.tokens.nonce_use(self.lease.key(), origin).map(Ok)
    }

    /// The credentials of the call's lease: the cached ones, or ones fetched now.
    pub async fn credentials(&self) -> Result<Credentials, AuthError> {
        self.tokens.get(&self.lease, self.prepared.refresh_before, || self.fetch()).await
    }

    async fn fetch(&self) -> Result<Credentials, AuthError> {
        Fetcher { tokens: &self.tokens, provider: &*self.provider, redactor: &self.redactor }
            .fetch(&self.prepared)
            .await
    }
}

/// A fetch of credentials, boxed so an auth's fetch can await its sources' fetches.
type Fetched<'f> = Pin<Box<dyn Future<Output = Result<Credentials, AuthError>> + Send + 'f>>;

/// Fetches one prepared auth's credentials, first each auth it takes a token from, through
/// the token cache, and masks what it gets.
#[derive(Clone, Copy)]
struct Fetcher<'s> {
    tokens: &'s TokenCache,
    provider: &'s dyn AuthProvider,
    redactor: &'s Redactor,
}

impl Fetcher<'_> {
    fn fetch<'f>(self, prepared: &'f Prepared) -> Fetched<'f>
    where
        Self: 'f,
    {
        Box::pin(async move {
            let (request, stale_in) = self.with_tokens(prepared).await?;
            let credentials = self.provider.credentials(&request).await?;
            self.redactor.hide_values(hidden(&credentials));
            self.redactor.hide_headers(credentials.headers.iter().map(|(name, _)| name));
            let expires_in = credentials.expires_in.into_iter().chain(stale_in).min();
            Ok(credentials.expiring(expires_in))
        })
    }

    /// `prepared`'s request with each source's token in its setting, and how long until the
    /// first source goes stale.
    async fn with_tokens(self, prepared: &Prepared) -> Result<(AuthRequest, Option<Duration>), AuthError> {
        let mut request = prepared.request.clone();
        let mut stale_in: Option<Duration> = None;
        for (setting, source) in &prepared.sources {
            let lease = Lease::new(source.key);
            let credentials = self.tokens.get(&lease, source.refresh_before, || self.fetch(source)).await?;
            request.settings.insert(setting.clone(), Value::String(token(&source.request.auth, &credentials)?));
            stale_in = stale_in.into_iter().chain(self.tokens.stale_in(source.key)).min();
        }
        Ok((request, stale_in))
    }
}

/// The token in `credentials`' `authorization` header, after its scheme word.
fn token(auth: &str, credentials: &Credentials) -> Result<String, AuthError> {
    let header = credentials.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(AUTHORIZATION.as_str()));
    let token = header.and_then(|(_, value)| value.expose().split_once(' ')).map(|(_, token)| token.trim());
    let missing =
        || AuthError::Malformed { auth: auth.to_owned(), missing: "token in an `authorization` header".into() };
    token.filter(|token| !token.is_empty()).map(str::to_owned).ok_or_else(missing)
}

#[async_trait]
impl RequestStage for AuthStage {
    async fn apply(&self, request: RenderedRequest) -> Result<RenderedRequest, TransportError> {
        let credentials = self.credentials().await.map_err(TransportError::Credentials)?;
        attach(request, &credentials).ok_or_else(|| {
            let (auth, missing) = (self.prepared.request.auth.clone(), "usable header, cookie or query value".into());
            TransportError::Credentials(AuthError::Malformed { auth, missing })
        })
    }
}

/// What the redactor must mask once `credentials` arrive: each value, and the token after a
/// scheme such as `Bearer `, which can show up on its own (in the response that issued it).
fn hidden(credentials: &Credentials) -> Vec<&str> {
    let tokens = credentials.values().filter_map(|value| value.split_once(' ').map(|(_, token)| token.trim()));
    credentials.values().chain(tokens).collect()
}

/// `request` with `credentials` on it, or `None` when one of them cannot go in a request.
fn attach(mut request: RenderedRequest, credentials: &Credentials) -> Option<RenderedRequest> {
    for (name, value) in &credentials.headers {
        request.headers.insert(HeaderName::try_from(name.as_str()).ok()?, sensitive(value.expose())?);
    }
    if !credentials.cookies.is_empty() {
        let cookie = cookies(request.headers.get(COOKIE), &credentials.cookies);
        request.headers.insert(COOKIE, sensitive(&cookie)?);
    }
    if !credentials.query.is_empty() {
        request.uri = with_query(&request.uri, &credentials.query)?;
    }
    Some(request)
}

fn sensitive(value: &str) -> Option<HeaderValue> {
    let mut value = HeaderValue::try_from(value).ok()?;
    value.set_sensitive(true);
    Some(value)
}

/// The request's own cookies, then the credentials', as one `Cookie` header.
fn cookies(own: Option<&HeaderValue>, added: &[(String, Secret)]) -> String {
    let own = own.and_then(|value| value.to_str().ok()).filter(|own| !own.is_empty());
    let added = added.iter().map(|(name, value)| format!("{name}={}", value.expose()));
    own.map(str::to_owned).into_iter().chain(added).collect::<Vec<_>>().join("; ")
}

fn with_query(uri: &Uri, added: &[(String, Secret)]) -> Option<Uri> {
    let mut url = uri.to_string();
    for (name, value) in added {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&request::encode(name));
        url.push('=');
        url.push_str(&request::encode(value.expose()));
    }
    url.parse().ok()
}

/// The retry of a call that uses auth: when a response has one of the `refreshOn` statuses
/// it drops the credentials the call used, unless another request has already fetched them
/// again, and retries at once, a single time per call; otherwise the call's own retry decides.
pub struct RefreshOn {
    inner: Arc<dyn RetryPolicy>,
    tokens: Arc<TokenCache>,
    lease: Arc<Lease>,
    statuses: Vec<StatusPattern>,
    fired: AtomicBool,
}

impl fmt::Debug for RefreshOn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RefreshOn").field("statuses", &self.statuses).finish_non_exhaustive()
    }
}

impl RefreshOn {
    pub fn new(
        inner: Arc<dyn RetryPolicy>,
        (tokens, lease): (Arc<TokenCache>, Arc<Lease>),
        statuses: Vec<StatusPattern>,
    ) -> Self {
        Self { inner, tokens, lease, statuses, fired: AtomicBool::new(false) }
    }
}

impl RetryPolicy for RefreshOn {
    fn delay(&self, attempt: &Attempted<'_>) -> Option<Duration> {
        let status = attempt.result.as_ref().ok().map(|exchange| exchange.response.status.as_u16());
        if status.is_some_and(|status| self.statuses.iter().any(|pattern| pattern.matches(status)))
            && !self.fired.swap(true, Ordering::SeqCst)
        {
            self.tokens.invalidate(&self.lease);
            return Some(Duration::ZERO);
        }
        self.inner.delay(attempt)
    }
}

#[cfg(test)]
#[path = "stage_tests.rs"]
mod tests;
