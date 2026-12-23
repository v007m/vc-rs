//! The `jwt` auth type (D771, D775, D776): a token minted from the definition's `claims` and
//! signed with its `key`, sent in a header or query parameter. Its credentials expire with the
//! token, so the executor's token cache mints a fresh one `refreshBefore` ahead of `exp`.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use http::header::AUTHORIZATION;
use serde_json::Value;
use vc_interfaces::{AuthError, AuthProvider, AuthRequest, Clock, Credentials, Random};

use super::{Alg, KeyError, Object, SigningKey, Stamp, claims, header, jti, mint};
use crate::token::{JwtSigner, required};

/// How long a token lasts when `expiresIn` is not set, in seconds (D775).
const LIFETIME: u64 = 5 * 60;

/// What a header token is written after unless `prefix` says otherwise (D776).
const PREFIX: &str = "Bearer";

/// The `prefix` that writes the bare token.
const NO_PREFIX: &str = "none";

/// The query parameter a token goes in with `in: query` and no `name` (RFC 6750 section 2.3).
const QUERY_NAME: &str = "access_token";

/// `jwt`: mints and signs a token for each fetch. `iat` comes from `clock` and `jti` from
/// `random`, so tests mint at a fixed time with a fixed `jti`.
pub struct JwtAuth {
    clock: Arc<dyn Clock>,
    random: Arc<dyn Random>,
}

impl JwtAuth {
    /// Tokens issued at `clock`'s time, with `jti`s drawn from `random`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, random: Arc<dyn Random>) -> Self {
        Self { clock, random }
    }

    /// A token from `request`'s settings, its `claims` written over `defaults` and lasting
    /// `lifetime` seconds unless `expiresIn` says otherwise; with how long it lasts when vc
    /// stamped `exp`, so it is minted again before then.
    fn token(
        &self,
        request: &AuthRequest,
        defaults: &Object,
        lifetime: u64,
    ) -> Result<(String, Option<Duration>), AuthError> {
        let key = signing_key(request)?;
        let (written, lifetime) = (object(request, "claims")?, self::lifetime(request, lifetime)?);
        let key_id = request.text("keyId").filter(|id| !id.is_empty());
        let header = header(key.alg(), key_id, &object(request, "headers")?);
        let mut merged = defaults.clone();
        merged.extend(written.clone());
        issued(request, &merged)?;
        let token =
            mint(&key, &header, &claims(&merged, &self.stamp(lifetime))).map_err(|error| key_error(request, &error))?;
        let reminted = !written.contains_key("exp") && !written.contains_key("iat");
        Ok((token, reminted.then(|| Duration::from_secs(lifetime))))
    }

    /// What vc stamps on a token lasting `lifetime` seconds that is minted now.
    fn stamp(&self, lifetime: u64) -> Stamp {
        let jti = jti(self.random.next_u64(), self.random.next_u64());
        Stamp { now: self.clock.now_ms() / 1000, lifetime, jti }
    }
}

impl fmt::Debug for JwtAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JwtAuth").finish_non_exhaustive()
    }
}

#[async_trait]
impl AuthProvider for JwtAuth {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let (token, lasts) = self.token(request, &Object::new(), LIFETIME)?;
        Ok(sent(request, token)?.expiring(lasts))
    }
}

/// The assertions the token endpoint sends: a `clientAssertion` and an `oauth2JwtBearer` grant.
impl JwtSigner for JwtAuth {
    fn sign(&self, block: &AuthRequest, defaults: &Object, lifetime: u64) -> Result<String, AuthError> {
        self.token(block, defaults, lifetime).map(|(token, _)| token)
    }
}

/// The definition's `key`, read for its `alg`; either one left out is missing before the other
/// is read.
fn signing_key(request: &AuthRequest) -> Result<SigningKey, AuthError> {
    let (alg, key) = (required(request, "alg")?, required(request, "key")?);
    let alg = Alg::named(alg).map_err(|error| key_error(request, &error))?;
    SigningKey::read(alg, key).map_err(|error| key_error(request, &error))
}

/// The map setting `name`, empty when it is not set.
fn object(request: &AuthRequest, name: &str) -> Result<Object, AuthError> {
    match request.settings.get(name) {
        None | Some(Value::Null) => Ok(Object::new()),
        Some(Value::Object(object)) => Ok(object.clone()),
        Some(_) => Err(AuthError::Missing { auth: request.auth.clone(), key: format!("{name}: a map") }),
    }
}

/// Refuses a written `iat` that is not a whole number of seconds when `exp` is not written too,
/// as vc counts `exp` from it.
fn issued(request: &AuthRequest, claims: &Object) -> Result<(), AuthError> {
    let Some(iat) = claims.get("iat") else { return Ok(()) };
    if iat.is_u64() || claims.contains_key("exp") {
        return Ok(());
    }
    Err(AuthError::Missing { auth: request.auth.clone(), key: "claims.iat: a whole number of seconds".to_owned() })
}

/// `expiresIn` in seconds, as the executor renders it; `unset` when it is not set.
fn lifetime(request: &AuthRequest, unset: u64) -> Result<u64, AuthError> {
    let Some(value) = request.settings.get("expiresIn") else { return Ok(unset) };
    let unread = || AuthError::Missing { auth: request.auth.clone(), key: "expiresIn: a duration".to_owned() };
    value.as_u64().ok_or_else(unread)
}

/// `token` where `in` puts it: the header `name` (`authorization`) after `prefix` (`Bearer`),
/// or the query parameter `name` (`access_token`).
fn sent(request: &AuthRequest, token: String) -> Result<Credentials, AuthError> {
    let place = request.text("in").unwrap_or("header");
    if place.eq_ignore_ascii_case("query") {
        return Ok(Credentials::query(request.text("name").unwrap_or(QUERY_NAME), token));
    }
    if !place.eq_ignore_ascii_case("header") {
        return Err(AuthError::Missing { auth: request.auth.clone(), key: "in: header or query".to_owned() });
    }
    let name = request.text("name").map_or_else(|| AUTHORIZATION.as_str().to_owned(), str::to_ascii_lowercase);
    let value = match request.text("prefix").unwrap_or(PREFIX) {
        NO_PREFIX | "" => token,
        prefix => format!("{prefix} {token}"),
    };
    Ok(Credentials::header(name, value))
}

/// `error` as V5133: it names the key's form, never its bytes.
fn key_error(request: &AuthRequest, error: &KeyError) -> AuthError {
    AuthError::Key { auth: request.auth.clone(), reason: error.to_string() }
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
