//! The auth types by `type` name (D106): one entry each, and no plugin types.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Credentials, Transport};
#[cfg(not(target_family = "wasm"))]
use vc_interfaces::{Browser, Clock, Keychain, Random};

#[cfg(not(target_family = "wasm"))]
use crate::exchange::TokenExchange;
use crate::token::TokenEndpoint;
use crate::{ApiKey, AwsSigV4, Basic, Bearer, ClientCredentials, Flow, Mtls, PasswordGrant, RefreshGrant};
#[cfg(not(target_family = "wasm"))]
use crate::{AuthorizationCode, DeviceCodeAuth, DigestAuth, JwtAuth, jwt::JwtBearer};

/// What the standard auth types reach the outside through.
#[cfg(not(target_family = "wasm"))]
#[expect(clippy::exhaustive_structs, reason = "parameter object the engine fills field by field (D805)")]
pub struct AuthPorts {
    /// How token endpoints are reached.
    pub transport: Arc<dyn Transport>,
    /// What the browser sign-in opens.
    pub browser: Arc<dyn Browser>,
    /// Where refresh tokens are kept, when there is a keychain.
    pub keychain: Option<Arc<dyn Keychain>>,
    /// The time a JWT is issued at.
    pub clock: Arc<dyn Clock>,
    /// Where a JWT's `jti` comes from: a fresh source, never the run's seed (D795).
    pub random: Arc<dyn Random>,
}

/// Every auth type, by the name `type:` gives it. It is a provider too: it hands each request
/// to the entry for its `kind`.
#[derive(Clone, Default)]
pub struct AuthTypes {
    by_kind: BTreeMap<String, Arc<dyn AuthProvider>>,
}

impl AuthTypes {
    /// No types.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The standard types, reaching the outside through `ports`: `jwt` and `oauth2JwtBearer`
    /// mint at `clock`'s time, and every `oauth2*` type signs its `clientAssertion` the same way.
    #[cfg(not(target_family = "wasm"))]
    #[must_use]
    pub fn standard(ports: AuthPorts) -> Self {
        let digest = Arc::new(DigestAuth::new(Arc::clone(&ports.random)));
        let jwt = Arc::new(JwtAuth::new(ports.clock, ports.random));
        let endpoint = TokenEndpoint::new(Arc::clone(&ports.transport)).signing(jwt.clone());
        let (transport, browser) = (Arc::clone(&ports.transport), Arc::clone(&ports.browser));
        let device = DeviceCodeAuth::new(transport, browser, ports.keychain.clone()).posting(endpoint.clone());
        let code = AuthorizationCode::new(ports.transport, ports.browser, ports.keychain).signing(jwt.clone());
        Self::grants(endpoint.clone())
            .with("oauth2AuthorizationCode", Arc::new(code))
            .with("oauth2DeviceCode", Arc::new(device))
            .with("oauth2TokenExchange", Arc::new(TokenExchange(endpoint.clone().anonymous())))
            .with("oauth2JwtBearer", Arc::new(JwtBearer::new(endpoint, jwt.clone())))
            .with("jwt", jwt)
            .with("digest", digest)
    }

    /// The standard types but those that sign, draw nonces or open a browser (`jwt`,
    /// `oauth2JwtBearer`, `oauth2AuthorizationCode`, `oauth2DeviceCode`, `oauth2TokenExchange`,
    /// `digest` and `clientAssertion`): what a build with no signer, no browser
    /// to open and no port to listen on (the playground) can run.
    #[must_use]
    pub fn headless(transport: Arc<dyn Transport>) -> Self {
        Self::grants(TokenEndpoint::new(transport))
    }

    /// The types every build has, the grants posting to `endpoint`.
    fn grants(endpoint: TokenEndpoint) -> Self {
        Self::new()
            .with("basic", Arc::new(Basic))
            .with("bearer", Arc::new(Bearer))
            .with("apiKey", Arc::new(ApiKey))
            .with("flow", Arc::new(Flow))
            .with("mtls", Arc::new(Mtls))
            .with("awsSigV4", Arc::new(AwsSigV4))
            .with("oauth2ClientCredentials", Arc::new(ClientCredentials(endpoint.clone())))
            .with("oauth2Password", Arc::new(PasswordGrant(endpoint.clone())))
            .with("oauth2RefreshToken", Arc::new(RefreshGrant(endpoint)))
    }

    /// These types, with `kind` added or replaced.
    #[must_use]
    pub fn with(mut self, kind: &str, provider: Arc<dyn AuthProvider>) -> Self {
        self.by_kind.insert(kind.to_owned(), provider);
        self
    }
}

impl fmt::Debug for AuthTypes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.by_kind.keys()).finish()
    }
}

#[async_trait]
impl AuthProvider for AuthTypes {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let unknown = || AuthError::Unknown { kind: request.kind.clone() };
        self.by_kind.get(&request.kind).ok_or_else(unknown)?.credentials(request).await
    }

    fn signs(&self, request: &AuthRequest) -> bool {
        self.by_kind.get(&request.kind).is_some_and(|provider| provider.signs(request))
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
