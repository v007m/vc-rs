//! The OAuth 2.0 token endpoint (RFC 6749 section 3.2), shared by every `oauth2*` type, and how
//! the client authenticates there ([`ClientAuth`]): HTTP Basic, a signed `clientAssertion`
//! (RFC 7523 section 2.2), `client_id` alone, or, for `oauth2JwtBearer`, no client at all.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use http::{HeaderValue, Method, StatusCode, Uri};
use serde_json::{Map, Value};
use vc_interfaces::{AuthError, AuthRequest, Credentials, SendContext, Transport, TransportError};
use vc_model::RenderedRequest;

const FORM: &str = "application/x-www-form-urlencoded";

/// The setting that signs a JWT for the client instead of sending `clientSecret` (D777).
const ASSERTION: &str = "clientAssertion";

/// What `client_assertion_type` says the client assertion is (RFC 7523 section 2.2).
const ASSERTION_TYPE: &str = "urn:ietf:params:oauth:client-assertion-type:jwt-bearer";

/// How long a client assertion is good for unless its `expiresIn` says otherwise (D777).
const ASSERTION_LIFETIME: u64 = 60;

/// Signs the JWTs a token request carries: a `clientAssertion` and an `oauth2JwtBearer` grant.
/// The `jwt` type implements it; the WebAssembly build has none, since it cannot sign.
pub trait JwtSigner: Send + Sync {
    /// A JWT from `block`'s settings (`alg`, `key`, `keyId`, `claims`, `headers` and
    /// `expiresIn`), its `claims` written over `defaults`, lasting `lifetime` seconds unless
    /// `expiresIn` says otherwise.
    ///
    /// # Errors
    ///
    /// [`AuthError::Missing`] for a setting left out and [`AuthError::Key`] for a key that
    /// cannot sign.
    fn sign(&self, block: &AuthRequest, defaults: &Map<String, Value>, lifetime: u64) -> Result<String, AuthError>;
}

/// `key=value` pairs, form-encoded as a form body is (D273), joined with `&`.
pub fn encode(pairs: &[(&str, &str)]) -> String {
    vc_model::form_pairs(pairs.iter().copied())
}

/// The setting `key` as text.
///
/// # Errors
///
/// [`AuthError::Missing`] when it is not set or not text.
pub fn required<'r>(request: &'r AuthRequest, key: &str) -> Result<&'r str, AuthError> {
    request.text(key).ok_or_else(|| AuthError::Missing { auth: request.auth.clone(), key: key.to_owned() })
}

/// `scopes` as one space-separated value: a list or a string as written.
pub fn scopes(request: &AuthRequest) -> Option<String> {
    match request.settings.get("scopes")? {
        Value::String(scopes) => Some(scopes.clone()),
        Value::Array(scopes) => Some(scopes.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
        _ => None,
    }
}

/// A token from the endpoint: the access token and, when it gave one, the refresh token.
#[derive(Clone)]
pub struct Token {
    /// The credentials the access token gives.
    pub credentials: Credentials,
    /// The refresh token, for the sign-ins to keep.
    #[cfg_attr(target_family = "wasm", expect(dead_code, reason = "the WebAssembly build has no browser sign-in"))]
    pub refresh: Option<String>,
}

impl Token {
    /// The credentials, the refresh token hidden too: it is never sent (D1545).
    #[cfg(not(target_family = "wasm"))]
    pub fn hiding_refresh(self) -> Credentials {
        let refresh = self.refresh.map(vc_interfaces::Secret::new);
        self.credentials.hiding(refresh)
    }
}

/// Posts a grant to the definition's `tokenUrl`, the client authenticating as [`ClientAuth`]
/// says.
#[derive(Clone)]
pub struct TokenEndpoint {
    transport: Arc<dyn Transport>,
    signer: Option<Arc<dyn JwtSigner>>,
    anonymous: bool,
}

impl TokenEndpoint {
    /// An endpoint reached through `transport`, for a client that has a `clientId`.
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self { transport, signer: None, anonymous: false }
    }

    /// This endpoint, signing each `clientAssertion` with `signer`.
    #[cfg(not(target_family = "wasm"))]
    #[must_use]
    pub fn signing(self, signer: Arc<dyn JwtSigner>) -> Self {
        Self { signer: Some(signer), ..self }
    }

    /// This endpoint, posting with no client at all when the definition names none.
    #[cfg(not(target_family = "wasm"))]
    #[must_use]
    pub fn anonymous(self) -> Self {
        Self { anonymous: true, ..self }
    }

    /// The token for `grant`, a list of form fields.
    ///
    /// # Errors
    ///
    /// [`AuthError`] when the endpoint cannot be reached, refuses or gives no access token.
    pub async fn token(&self, request: &AuthRequest, grant: &[(&str, &str)]) -> Result<Token, AuthError> {
        self.form(request, "tokenUrl", grant).await?.token(request)
    }

    /// The answer to `fields` posted to the URL in the setting `url_key`, the client
    /// authenticating as at the token endpoint.
    ///
    /// # Errors
    ///
    /// [`AuthError`] when the URL is missing or the endpoint cannot be reached.
    pub async fn form(
        &self,
        request: &AuthRequest,
        url_key: &str,
        fields: &[(&str, &str)],
    ) -> Result<Answered, AuthError> {
        let sent = self.post(request, url_key, fields)?;
        let ctx = SendContext { client_cert: request.client_cert, ..SendContext::default() };
        let exchange = self.transport.send(sent, &ctx).await;
        let unreachable =
            |error: TransportError| AuthError::Unreachable { auth: request.auth.clone(), reason: error.to_string() };
        let exchange = exchange.map_err(unreachable)?;
        Ok(Answered { status: exchange.response.status, body: exchange.response.body })
    }

    /// `fields` as a form posted to the setting `url_key`'s URL, with the client's authentication.
    fn post(
        &self,
        request: &AuthRequest,
        url_key: &str,
        fields: &[(&str, &str)],
    ) -> Result<RenderedRequest, AuthError> {
        let url = required(request, url_key)?;
        let invalid = || AuthError::Missing { auth: request.auth.clone(), key: url_key.to_owned() };
        let uri = Uri::try_from(url).map_err(|_| invalid())?;
        let client = self.client(request, url)?;
        let mut fields = fields.to_vec();
        fields.extend(request.text("audience").map(|audience| ("audience", audience)));
        fields.extend(client.fields());
        let mut sent = RenderedRequest::new(Method::POST, uri);
        if let Some(basic) = client.basic() {
            sent.headers.insert(AUTHORIZATION, basic.map_err(|_| invalid())?);
        }
        sent.headers.insert(CONTENT_TYPE, HeaderValue::from_static(FORM));
        sent.headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        sent.body = Bytes::from(encode(&fields));
        Ok(sent)
    }

    /// How the client authenticates: a `clientAssertion` wins, then a `clientSecret`; with
    /// neither, `clientId` alone, or nothing when the endpoint is anonymous and names no client.
    fn client<'r>(&self, request: &'r AuthRequest, url: &str) -> Result<ClientAuth<'r>, AuthError> {
        let Some(client) = request.text("clientId") else {
            let named = request.settings.contains_key(ASSERTION) || request.text("clientSecret").is_some();
            let missing = || AuthError::Missing { auth: request.auth.clone(), key: "clientId".to_owned() };
            return (self.anonymous && !named).then_some(ClientAuth::Anonymous).ok_or_else(missing);
        };
        if let Some(block) = request.settings.get(ASSERTION) {
            return Ok(ClientAuth::Assertion(client, self.assertion(request, block, (client, url))?));
        }
        Ok(request.text("clientSecret").map_or(ClientAuth::Public(client), |secret| ClientAuth::Basic(client, secret)))
    }

    /// The `clientAssertion` `block`, signed with `iss` and `sub` the client and `aud` the
    /// token endpoint unless its `claims` say otherwise (RFC 7523 section 3).
    fn assertion(
        &self,
        request: &AuthRequest,
        block: &Value,
        (client, url): (&str, &str),
    ) -> Result<String, AuthError> {
        let Some(settings) = block.as_object() else {
            return Err(AuthError::Missing { auth: request.auth.clone(), key: format!("{ASSERTION}: a map") });
        };
        let Some(signer) = &self.signer else {
            let reason = "this build cannot sign a JWT; run it with `vc`".to_owned();
            return Err(AuthError::Key { auth: request.auth.clone(), reason });
        };
        let block = AuthRequest::new(request.auth.clone(), ASSERTION, settings.clone());
        let defaults = [("iss", client), ("sub", client), ("aud", url)];
        let defaults = defaults.into_iter().map(|(name, value)| (name.to_owned(), Value::from(value))).collect();
        signer.sign(&block, &defaults, ASSERTION_LIFETIME).map_err(nested)
    }
}

/// `error` from signing the `clientAssertion` block, a setting missing there named under it.
fn nested(error: AuthError) -> AuthError {
    match error {
        AuthError::Missing { auth, key } => AuthError::Missing { auth, key: format!("{ASSERTION}.{key}") },
        other => other,
    }
}

/// An endpoint's answer to a form. The body stays here: only a token or an `error` code from
/// the RFCs' list leaves it, so a token body is never kept.
pub struct Answered {
    status: StatusCode,
    body: Bytes,
}

impl Answered {
    /// The token a success gives.
    ///
    /// # Errors
    ///
    /// [`AuthError::Rejected`] for any other status, [`AuthError::Malformed`] for a body with no
    /// access token.
    pub fn token(&self, request: &AuthRequest) -> Result<Token, AuthError> {
        if !self.status.is_success() {
            return Err(AuthError::Rejected { auth: request.auth.clone(), status: self.status.as_u16() });
        }
        parse(request, &self.body)
    }

    /// The JSON body of a success.
    ///
    /// # Errors
    ///
    /// [`AuthError::Rejected`] for any other status, [`AuthError::Malformed`] for a body that is
    /// not JSON.
    pub fn json(&self, request: &AuthRequest) -> Result<Value, AuthError> {
        if !self.status.is_success() {
            return Err(AuthError::Rejected { auth: request.auth.clone(), status: self.status.as_u16() });
        }
        let malformed = || AuthError::Malformed { auth: request.auth.clone(), missing: "JSON body".to_owned() };
        serde_json::from_slice(&self.body).map_err(|_| malformed())
    }

    /// Whether the endpoint is busy (429) or failing (5xx), so a poll waits longer.
    pub fn busy(&self) -> bool {
        self.status == StatusCode::TOO_MANY_REQUESTS || self.status.is_server_error()
    }

    /// A refusal's `error` code, when RFC 6749, RFC 8628 or RFC 8693 names it; nothing else of
    /// the body leaves.
    pub fn error(&self) -> Option<&'static str> {
        if self.status.is_success() {
            return None;
        }
        let parsed: Value = serde_json::from_slice(&self.body).ok()?;
        let code = parsed.get("error")?.as_str()?;
        ERRORS.iter().copied().find(|known| *known == code)
    }
}

/// The `error` codes a token or device authorization endpoint answers with (RFC 6749 section
/// 5.2, RFC 8628 section 3.5, RFC 8693 section 2.2.2).
const ERRORS: [&str; 11] = [
    "invalid_request",
    "invalid_client",
    "invalid_grant",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
    "authorization_pending",
    "slow_down",
    "access_denied",
    "expired_token",
    "invalid_target",
];

/// How the client authenticates at the token endpoint (RFC 6749 section 2.3).
enum ClientAuth<'r> {
    /// HTTP Basic with the client's ID and secret, each form-encoded first (section 2.3.1).
    Basic(&'r str, &'r str),
    /// `client_id` with a signed `client_assertion` (`private_key_jwt`, RFC 7523 section 2.2).
    Assertion(&'r str, String),
    /// `client_id` alone: a public client.
    Public(&'r str),
    /// No client: an `oauth2JwtBearer` grant the endpoint takes on the assertion alone.
    Anonymous,
}

impl ClientAuth<'_> {
    /// The form fields that name the client.
    fn fields(&self) -> Vec<(&str, &str)> {
        match self {
            Self::Assertion(client, assertion) => {
                vec![("client_id", client), ("client_assertion_type", ASSERTION_TYPE), ("client_assertion", assertion)]
            }
            Self::Public(client) => vec![("client_id", client)],
            Self::Basic(..) | Self::Anonymous => Vec::new(),
        }
    }

    /// The `Authorization` header for HTTP Basic; `None` for any other way.
    fn basic(&self) -> Option<Result<HeaderValue, http::header::InvalidHeaderValue>> {
        let Self::Basic(client, secret) = self else { return None };
        let pair = format!("{}:{}", encode_one(client), encode_one(secret));
        Some(HeaderValue::try_from(format!("Basic {}", STANDARD.encode(pair))))
    }
}

/// RFC 6749 section 2.3.1: the client ID and secret are form-encoded before Basic encoding.
fn encode_one(text: &str) -> String {
    vc_model::form_text(text)
}

fn parse(request: &AuthRequest, body: &[u8]) -> Result<Token, AuthError> {
    let malformed = |missing: &str| AuthError::Malformed { auth: request.auth.clone(), missing: missing.to_owned() };
    let parsed: Value = serde_json::from_slice(body).map_err(|_| malformed("JSON body"))?;
    let access = parsed.get("access_token").and_then(Value::as_str).ok_or_else(|| malformed("access_token"))?;
    let kind = parsed.get("token_type").and_then(Value::as_str).unwrap_or("Bearer");
    // A token exchange answers `N_A` for a token that is not an OAuth access token; it is sent
    // as a bearer token all the same (RFC 8693 section 2.2.1).
    let bearer = kind.eq_ignore_ascii_case("bearer") || kind.eq_ignore_ascii_case("N_A");
    let kind = if bearer { "Bearer" } else { kind };
    let expires_in = parsed.get("expires_in").and_then(seconds).map(Duration::from_secs);
    let credentials = Credentials::header(AUTHORIZATION.as_str(), format!("{kind} {access}")).expiring(expires_in);
    let refresh = parsed.get("refresh_token").and_then(Value::as_str).map(str::to_owned);
    Ok(Token { credentials, refresh })
}

/// `expires_in` as a number, or as a string some servers send.
fn seconds(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod tests;
