//! `digest`: its credentials are a signer that answers the challenge the executor holds for the
//! request's origin, and reads new challenges from refused responses (D1531–D1536).

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use http::header::AUTHORIZATION;
use http::{HeaderMap, HeaderValue};
use vc_interfaces::{
    AuthError, AuthProvider, AuthRequest, Challenge, Credentials, Random, RequestSigner, Secret, Signer, Signing,
};
use vc_model::RenderedRequest;

use super::answer::{Algorithm, Answer, authorization};
use super::challenge::{Pins, choose, info_params, offered};
use crate::sigv4::hex;
use crate::token::required;

/// The response header that may carry the next nonce (RFC 7616 section 3.5).
const AUTHENTICATION_INFO: &str = "authentication-info";

/// How many random bytes make a client nonce.
const CNONCE_BYTES: usize = 16;

/// The `digest` auth type. It draws each client nonce from `random`, a fresh source and never
/// the run's seed (D1532).
pub struct DigestAuth {
    random: Arc<dyn Random>,
}

impl DigestAuth {
    /// The type, drawing client nonces from `random`.
    pub fn new(random: Arc<dyn Random>) -> Self {
        Self { random }
    }
}

impl fmt::Debug for DigestAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DigestAuth").finish_non_exhaustive()
    }
}

#[async_trait]
impl AuthProvider for DigestAuth {
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError> {
        let signer = DigestSigner::from_request(request, Arc::clone(&self.random))?;
        let hidden = vec![signer.password.clone()];
        Ok(Credentials::signed(Signer::new(Arc::new(signer), hidden)))
    }

    fn signs(&self, _request: &AuthRequest) -> bool {
        true
    }
}

/// One `digest` definition's rendered settings. `Debug` shows the user and pins only.
struct DigestSigner {
    auth: String,
    username: String,
    password: Secret,
    algorithm: Option<String>,
    qop: Option<String>,
    random: Arc<dyn Random>,
}

impl DigestSigner {
    /// The signer for `request`: `username`, `password` and the optional pins, checked.
    fn from_request(request: &AuthRequest, random: Arc<dyn Random>) -> Result<Self, AuthError> {
        let missing = |key: &str| AuthError::Missing { auth: request.auth.clone(), key: key.to_owned() };
        let algorithm = request.text("algorithm").map(str::to_owned);
        if algorithm.as_deref().is_some_and(|name| Algorithm::parse(name).is_none()) {
            return Err(missing("algorithm: MD5, MD5-sess, SHA-256, SHA-256-sess, SHA-512-256 or SHA-512-256-sess"));
        }
        let qop = request.text("qop").map(str::to_owned);
        if qop.as_deref().is_some_and(|qop| qop != "auth" && qop != "auth-int") {
            return Err(missing("qop: auth or auth-int"));
        }
        Ok(Self {
            auth: request.auth.clone(),
            username: required(request, "username")?.to_owned(),
            password: Secret::new(required(request, "password")?),
            algorithm,
            qop,
            random,
        })
    }

    fn pins(&self) -> Pins<'_> {
        Pins { algorithm: self.algorithm.as_deref(), qop: self.qop.as_deref() }
    }

    /// 16 fresh random bytes as hex.
    fn cnonce(&self) -> String {
        let bytes: Vec<u8> = (0..CNONCE_BYTES / 8).flat_map(|_| self.random.next_u64().to_le_bytes()).collect();
        hex(&bytes)
    }

    fn refused(&self, reason: impl Into<String>) -> AuthError {
        AuthError::Challenge { auth: self.auth.clone(), reason: reason.into() }
    }
}

impl RequestSigner for DigestSigner {
    /// `request` with `authorization` answering the held challenge; unchanged when none is held,
    /// so the first request to an origin goes without credentials.
    fn sign(&self, mut request: RenderedRequest, at: &Signing) -> Result<RenderedRequest, AuthError> {
        let Some(nonce) = &at.nonce else { return Ok(request) };
        let uri = request.uri.path_and_query().map_or("/", |target| target.as_str());
        let uri = if uri.is_empty() { "/" } else { uri };
        let cnonce = self.cnonce();
        let answer = Answer {
            username: &self.username,
            password: &self.password,
            method: request.method.as_str(),
            uri,
            body: &request.body,
            cnonce: &cnonce,
            count: nonce.count,
        };
        let value = authorization(&nonce.challenge, &answer)
            .ok_or_else(|| self.refused(format!("vc does not answer Digest {}", nonce.challenge.algorithm)))?;
        let mut value =
            HeaderValue::try_from(value).map_err(|_| self.refused("the username or realm cannot go in a header"))?;
        value.set_sensitive(true);
        request.headers.insert(AUTHORIZATION, value);
        Ok(request)
    }

    fn challenge(&self, headers: &HeaderMap) -> Option<Result<Challenge, AuthError>> {
        choose(&offered(headers), self.pins()).map(|chosen| chosen.map_err(|reason| self.refused(reason)))
    }

    fn renewed(&self, headers: &HeaderMap, held: &Challenge) -> Option<Challenge> {
        let info = headers.get(AUTHENTICATION_INFO)?.to_str().ok()?;
        let next = info_params(info).into_iter().find(|(name, _)| name == "nextnonce")?.1;
        if next == held.nonce {
            return None;
        }
        let mut renewed = held.clone();
        (renewed.nonce, renewed.stale) = (next, false);
        Some(renewed)
    }
}

impl fmt::Debug for DigestSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DigestSigner")
            .field("algorithm", &self.algorithm)
            .field("qop", &self.qop)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "provider_tests.rs"]
mod tests;
