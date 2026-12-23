//! The challenge handshake of a call whose auth signs (D1533): a `401` the signer reads a
//! challenge from is answered at once, and a response that renews the held challenge (a Digest
//! `nextnonce`) replaces it. The handshake's retries are not counted against `http.retry`.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use http::StatusCode;
use vc_interfaces::{AuthError, Challenge, Signer};
use vc_model::{Exchange, wire_host};

use super::{Lease, TokenCache};
use crate::{Attempted, RetryPolicy};

/// The most answers one call sends: the first, and one more when the server says the nonce it
/// answered was stale.
const MOST_ANSWERS: u32 = 2;

/// What the handshake makes of one response.
enum Handshake {
    /// Not a challenge it answers: the inner policy decides.
    Pass,
    /// A challenge just remembered: send again at once with its answer.
    Answer,
    /// A challenge it answered already: the response stands.
    Stop,
}

/// Wraps the call's retry (`RefreshOn`, then `http.retry`) for an auth that signs.
pub struct ChallengeRetry {
    inner: Arc<dyn RetryPolicy>,
    tokens: Arc<TokenCache>,
    lease: Arc<Lease>,
    answered: AtomicU32,
}

impl fmt::Debug for ChallengeRetry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChallengeRetry").field("answered", &self.answered).finish_non_exhaustive()
    }
}

impl ChallengeRetry {
    pub fn new(inner: Arc<dyn RetryPolicy>, (tokens, lease): (Arc<TokenCache>, Arc<Lease>)) -> Self {
        Self { inner, tokens, lease, answered: AtomicU32::new(0) }
    }

    /// What to do with a response to a request signed by `signer`.
    fn decide(&self, signer: &Signer, exchange: &Exchange) -> Handshake {
        let Some(origin) = origin(exchange) else { return Handshake::Pass };
        let (key, headers) = (self.lease.key(), &exchange.response.headers);
        if let Some(renewed) = self.tokens.challenge(key, &origin).and_then(|held| signer.renewed(headers, &held)) {
            self.tokens.remember(key, &origin, renewed);
        }
        if exchange.response.status != StatusCode::UNAUTHORIZED {
            return Handshake::Pass;
        }
        let Some(found) = signer.challenge(headers) else { return Handshake::Pass };
        let answered = self.answered.load(Ordering::SeqCst);
        let again = answered == 0 || (answered < MOST_ANSWERS && found.as_ref().is_ok_and(stale));
        if !again {
            return Handshake::Stop;
        }
        self.answered.fetch_add(1, Ordering::SeqCst);
        self.hold(&origin, found);
        Handshake::Answer
    }

    /// Holds a challenge for the origin; one nothing can answer fails only this call, so the
    /// next call goes out unanswered and can get a fresh challenge (D1555).
    fn hold(&self, origin: &str, found: Result<Challenge, AuthError>) {
        match found {
            Ok(challenge) => self.tokens.remember(self.lease.key(), origin, challenge),
            Err(refused) => self.lease.refuse(refused),
        }
    }
}

/// Whether the server said the nonce answered was stale.
const fn stale(challenge: &Challenge) -> bool {
    challenge.stale
}

impl RetryPolicy for ChallengeRetry {
    fn delay(&self, attempt: &Attempted<'_>) -> Option<Duration> {
        let signer = self.lease.credentials().and_then(|credentials| credentials.signer);
        let pair = attempt.result.ok().zip(signer.as_ref());
        match pair.map_or(Handshake::Pass, |(exchange, signer)| self.decide(signer, exchange)) {
            Handshake::Answer => return Some(Duration::ZERO),
            Handshake::Stop => return None,
            Handshake::Pass => {}
        }
        let retries = attempt.retries.saturating_sub(self.answered.load(Ordering::SeqCst));
        self.inner.delay(&Attempted { retries, ..*attempt })
    }
}

/// The origin a challenge applies to: the scheme and the host as sent (D1534).
pub fn origin(exchange: &Exchange) -> Option<String> {
    uri_origin(&exchange.request.uri)
}

/// `scheme://host[:port]` of `uri`, the port only when it is not the scheme's own.
pub fn uri_origin(uri: &http::Uri) -> Option<String> {
    Some(format!("{}://{}", uri.scheme_str()?, wire_host(uri)?))
}

#[cfg(test)]
#[path = "challenge_tests.rs"]
mod tests;
