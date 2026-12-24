//! Signing a request as it leaves (D434), and answering a server's challenge in the signature
//! (D1536): `awsSigV4` signs with the time alone, `digest` answers the challenge its origin last
//! sent.

use std::fmt;
use std::sync::Arc;

use http::HeaderMap;
use vc_model::RenderedRequest;

use crate::{AuthError, Secret};

/// What a signer is told about the attempt it signs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Signing {
    /// When it leaves: UTC, milliseconds since the Unix epoch.
    pub now_ms: u64,
    /// The challenge held for the request's origin and this use of it, when there is one.
    pub nonce: Option<NonceUse>,
}

impl Signing {
    /// An attempt leaving at `now_ms`, with no challenge to answer.
    #[must_use]
    pub const fn at(now_ms: u64) -> Self {
        Self { now_ms, nonce: None }
    }

    /// This attempt, answering `nonce`.
    #[must_use]
    pub fn answering(self, nonce: NonceUse) -> Self {
        Self { nonce: Some(nonce), ..self }
    }
}

/// One use of a held challenge: the challenge, and how many requests have now answered it,
/// this one included (a Digest `nc`, from 1).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NonceUse {
    /// The challenge answered.
    pub challenge: Arc<Challenge>,
    /// Its count for this request.
    pub count: u32,
}

impl NonceUse {
    /// The `count`th use of `challenge`.
    #[must_use]
    pub const fn new(challenge: Arc<Challenge>, count: u32) -> Self {
        Self { challenge, count }
    }
}

/// A server's challenge, as the signer that read it chose to answer it: the executor keeps it
/// per origin and hands it back with each request (D1534). It holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Challenge {
    /// The protection space, `realm`.
    pub realm: String,
    /// The server's `nonce`.
    pub nonce: String,
    /// `opaque`, echoed back as written.
    pub opaque: Option<String>,
    /// The algorithm chosen, such as `SHA-256`.
    pub algorithm: String,
    /// The quality of protection chosen, such as `auth`; `None` for the RFC 2069 form.
    pub qop: Option<String>,
    /// Whether the server said the last nonce was stale, so the credentials still hold.
    pub stale: bool,
    /// Whether the username is sent hashed (`userhash=true`).
    pub userhash: bool,
}

impl Challenge {
    /// A challenge in `realm` with `nonce`, answered with `algorithm`.
    #[must_use]
    pub fn new(realm: impl Into<String>, nonce: impl Into<String>, algorithm: impl Into<String>) -> Self {
        let (realm, nonce, algorithm) = (realm.into(), nonce.into(), algorithm.into());
        Self { realm, nonce, opaque: None, algorithm, qop: None, stale: false, userhash: false }
    }
}

/// Signs a request as it leaves, when only the whole request can make the credential, as
/// `awsSigV4` and `digest` do (D434, D1536).
pub trait RequestSigner: Send + Sync {
    /// `request` signed for the attempt `at` describes.
    ///
    /// # Errors
    ///
    /// [`AuthError`] when the request cannot be signed; it never holds a secret.
    fn sign(&self, request: RenderedRequest, at: &Signing) -> Result<RenderedRequest, AuthError>;

    /// The challenge this signer answers among a refused response's `headers`: `None` when they
    /// hold none of its scheme, as for a signer that answers no challenge (the default), and an
    /// error when they hold only ones it cannot answer.
    fn challenge(&self, headers: &HeaderMap) -> Option<Result<Challenge, AuthError>> {
        let _ = headers;
        None
    }

    /// `held` renewed by any response's `headers`, such as a Digest `nextnonce`; none by
    /// default.
    fn renewed(&self, headers: &HeaderMap, held: &Challenge) -> Option<Challenge> {
        let _ = (headers, held);
        None
    }
}

/// A [`RequestSigner`] and the values it holds that the redactor must hide. `Debug` shows
/// neither; two are equal when they share one signer.
#[derive(Clone)]
pub struct Signer {
    signer: Arc<dyn RequestSigner>,
    hidden: Vec<Secret>,
}

impl Signer {
    /// `signer`, holding the values `hidden`.
    #[must_use]
    pub fn new(signer: Arc<dyn RequestSigner>, hidden: Vec<Secret>) -> Self {
        Self { signer, hidden }
    }

    /// `request` signed for the attempt `at` describes.
    ///
    /// # Errors
    ///
    /// The signer's [`AuthError`].
    pub fn sign(&self, request: RenderedRequest, at: &Signing) -> Result<RenderedRequest, AuthError> {
        self.signer.sign(request, at)
    }

    /// The challenge the signer answers among `headers`, or why it can answer none of them.
    #[must_use]
    pub fn challenge(&self, headers: &HeaderMap) -> Option<Result<Challenge, AuthError>> {
        self.signer.challenge(headers)
    }

    /// `held` renewed by `headers`.
    #[must_use]
    pub fn renewed(&self, headers: &HeaderMap, held: &Challenge) -> Option<Challenge> {
        self.signer.renewed(headers, held)
    }

    /// The values the redactor hides.
    pub(crate) fn hidden(&self) -> &[Secret] {
        &self.hidden
    }
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signer").finish_non_exhaustive()
    }
}

impl PartialEq for Signer {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.signer, &other.signer)
    }
}

impl Eq for Signer {}
