//! `oauth2JwtBearer` (D771): the JWT assertion grant (RFC 7523 section 2.1). vc mints a JWT from
//! the definition, as `jwt` does, posts it as the `assertion` and uses the access token it gets
//! back, which the token cache keeps; the assertion itself is never cached.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Credentials};

use super::Object;
use crate::token::{JwtSigner, TokenEndpoint, required, scopes};

/// What `grant_type` says the grant is (RFC 7523 section 2.1).
const GRANT: &str = "urn:ietf:params:oauth:grant-type:jwt-bearer";

/// How long an assertion is good for unless `expiresIn` says otherwise, in seconds (D775).
const LIFETIME: u64 = 5 * 60;

/// `oauth2JwtBearer`: signs an assertion with `signer` and trades it at the token endpoint.
pub struct JwtBearer {
    endpoint: TokenEndpoint,
    signer: Arc<dyn JwtSigner>,
}

impl JwtBearer {
    /// The grant, posted to `endpoint`, which may name no client, with assertions from `signer`.
    pub(crate) fn new(endpoint: TokenEndpoint, signer: Arc<dyn JwtSigner>) -> Self {
        Self { endpoint: endpoint.anonymous(), signer }
    }
}

impl fmt::Debug for JwtBearer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JwtBearer").finish_non_exhaustive()
    }
}

#[async_trait]
impl AuthProvider for JwtBearer {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let url = required(request, "tokenUrl")?;
        let defaults = Object::from_iter([("aud".to_owned(), Value::from(url))]);
        let assertion = self.signer.sign(request, &defaults, LIFETIME)?;
        let scope = scopes(request);
        let mut grant = vec![("grant_type", GRANT), ("assertion", assertion.as_str())];
        grant.extend(scope.as_deref().map(|scope| ("scope", scope)));
        Ok(self.endpoint.token(request, &grant).await?.credentials)
    }
}

#[cfg(test)]
#[path = "bearer_tests.rs"]
mod tests;
