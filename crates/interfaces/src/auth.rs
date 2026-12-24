//! Obtaining credentials for an `auth` definition (LLD "Auth and secrets", D106).

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Map, Value};
use vc_diagnostics::Code;

use crate::{CertChoice, Secret, Signer};

/// One `auth` definition with its settings rendered, ready for its type's provider.
///
/// The settings hold resolved secrets, so `Debug` shows only their keys.
#[derive(Clone)]
#[non_exhaustive]
pub struct AuthRequest {
    /// The definition's ID, for messages.
    pub auth: String,
    /// Its `type`, such as `oauth2ClientCredentials`.
    pub kind: String,
    /// Its other keys, rendered: `tokenUrl`, `clientId`, `scopes` and the rest.
    pub settings: Map<String, Value>,
    /// For a `flow`: its steps and `apply`, bound to this definition's vars by the executor.
    pub flow: Option<Arc<dyn ActionRunner>>,
    /// The client certificate a request the provider sends presents, such as a token request:
    /// the definition's `clientCert`, else the one whose hosts match.
    pub client_cert: CertChoice,
}

impl AuthRequest {
    /// A request for definition `auth` of type `kind` with `settings` and no flow.
    #[must_use]
    pub fn new(auth: impl Into<String>, kind: impl Into<String>, settings: Map<String, Value>) -> Self {
        Self { auth: auth.into(), kind: kind.into(), settings, flow: None, client_cert: CertChoice::Host }
    }

    /// This request, with the flow that runs its steps.
    #[must_use]
    pub fn with_flow(self, flow: Arc<dyn ActionRunner>) -> Self {
        Self { flow: Some(flow), ..self }
    }

    /// This request, presenting `choice` on what the provider sends.
    #[must_use]
    pub fn with_client_cert(self, choice: CertChoice) -> Self {
        Self { client_cert: choice, ..self }
    }

    /// The setting `key` as text, when it is a string.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<&str> {
        self.settings.get(key).and_then(Value::as_str)
    }
}

impl fmt::Debug for AuthRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthRequest")
            .field("auth", &self.auth)
            .field("kind", &self.kind)
            .field("settings", &self.settings.keys().collect::<Vec<_>>())
            .field("flow", &self.flow.is_some())
            .field("client_cert", &self.client_cert)
            .finish()
    }
}

/// What an auth adds to each request, and how long it holds. Every value is a [`Secret`], so
/// `Debug` hides them and the redactor masks them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Credentials {
    /// Headers to set, by name.
    pub headers: Vec<(String, Secret)>,
    /// Query parameters to add.
    pub query: Vec<(String, Secret)>,
    /// Cookies to send.
    pub cookies: Vec<(String, Secret)>,
    /// How long they hold from now; `None` when they never expire.
    pub expires_in: Option<Duration>,
    /// Signs each attempt as it leaves, after every other stage (D433, D434).
    pub signer: Option<Signer>,
    /// Values the redactor masks that are never sent, such as the refresh token or the subject
    /// token they were obtained with (D1545).
    pub hidden: Vec<Secret>,
}

impl Credentials {
    /// Credentials adding the header `name: value`.
    #[must_use]
    pub fn header(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self { headers: vec![(name.into(), Secret::new(value))], ..Self::default() }
    }

    /// Credentials adding the query parameter `name=value`.
    #[must_use]
    pub fn query(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self { query: vec![(name.into(), Secret::new(value))], ..Self::default() }
    }

    /// Credentials that add nothing but sign each request with `signer`.
    #[must_use]
    pub fn signed(signer: Signer) -> Self {
        Self { signer: Some(signer), ..Self::default() }
    }

    /// These credentials, the redactor also masking `values`, which are never sent.
    #[must_use]
    pub fn hiding(mut self, values: impl IntoIterator<Item = Secret>) -> Self {
        self.hidden.extend(values);
        self
    }

    /// These credentials, expiring `after` from now.
    #[must_use]
    pub fn expiring(self, after: Option<Duration>) -> Self {
        Self { expires_in: after, ..self }
    }

    /// Every value they hold, the signer's and the hidden ones too, for the redactor.
    pub fn values(&self) -> impl Iterator<Item = &str> {
        let all = self.headers.iter().chain(&self.query).chain(&self.cookies);
        let signer = self.signer.iter().flat_map(Signer::hidden).chain(&self.hidden);
        all.map(|(_, value)| value.expose()).chain(signer.map(Secret::expose))
    }
}

/// Obtains credentials for one `auth` type (D106). The auth adapter's registry is one too,
/// handing each request to the entry for its `kind`.
#[async_trait]
pub trait AuthProvider: Send + Sync {
    /// Credentials for `request`.
    ///
    /// # Errors
    ///
    /// [`AuthError`] when they cannot be obtained; it never holds a secret or a token body.
    async fn credentials(&self, request: &AuthRequest) -> Result<Credentials, AuthError>;

    /// Whether `request`'s credentials sign each request as it leaves, so the executor adds its
    /// sign stage (D434). The registry asks the entry for the request's type.
    fn signs(&self, request: &AuthRequest) -> bool {
        let _ = request;
        false
    }
}

/// Runs a `flow` definition's steps and renders its `apply` with what they saved.
#[async_trait]
pub trait ActionRunner: Send + Sync {
    /// The credentials the flow produces.
    ///
    /// # Errors
    ///
    /// [`AuthError::Flow`] when a step fails.
    async fn run(&self) -> Result<Credentials, AuthError>;
}

/// Why credentials could not be obtained: V5114, or V5133 for a signing key that cannot sign,
/// each with its own help. No variant holds a secret value, a key or a token response body.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AuthError {
    /// The token endpoint answered with an error status.
    #[error("the token endpoint for `{auth}` answered {status}")]
    Rejected {
        /// The definition's ID.
        auth: String,
        /// The status it answered with.
        status: u16,
    },
    /// The token endpoint could not be reached.
    #[error("cannot reach the token endpoint for `{auth}`: {reason}")]
    Unreachable {
        /// The definition's ID.
        auth: String,
        /// The transport's reason.
        reason: String,
    },
    /// The token endpoint answered 2xx without a usable token.
    #[error("the token response for `{auth}` has no {missing}")]
    Malformed {
        /// The definition's ID.
        auth: String,
        /// What it lacks, such as `access_token`.
        missing: String,
    },
    /// A setting the type needs is not set or not text.
    #[error("`{auth}` needs `{key}`")]
    Missing {
        /// The definition's ID.
        auth: String,
        /// The setting's key.
        key: String,
    },
    /// No provider handles the type.
    #[error("no auth type is called `{kind}`")]
    Unknown {
        /// The type as written.
        kind: String,
    },
    /// The browser sign-in did not complete.
    #[error("the browser sign-in for `{auth}` did not complete: {reason}")]
    Browser {
        /// The definition's ID.
        auth: String,
        /// What went wrong, such as a state mismatch or a timeout.
        reason: String,
    },
    /// A `flow` step failed.
    #[error("the `{auth}` flow failed: {reason}")]
    Flow {
        /// The definition's ID.
        auth: String,
        /// The step's failure, redacted.
        reason: String,
    },
    /// An auth plugin failed or returned no credentials.
    #[error("the `{auth}` auth plugin failed: {reason}")]
    Plugin {
        /// The definition's ID.
        auth: String,
        /// What went wrong.
        reason: String,
    },
    /// A server's challenge could not be answered, such as a Digest challenge of no algorithm
    /// the definition answers.
    #[error("cannot answer the challenge for `{auth}`: {reason}")]
    Challenge {
        /// The definition's ID.
        auth: String,
        /// What the server offers, never a nonce or a credential.
        reason: String,
    },
    /// A device sign-in did not complete (RFC 8628).
    #[error("the device sign-in for `{auth}` did not complete: {reason}; {}", reason.help())]
    Device {
        /// The definition's ID.
        auth: String,
        /// Why.
        reason: DeviceRefusal,
    },
    /// A signing key cannot be read or does not fit `alg` (V5133).
    #[error("the `{auth}` signing key cannot sign: {reason}")]
    Key {
        /// The definition's ID.
        auth: String,
        /// Why, naming the key's form and never its bytes.
        reason: String,
    },
}

impl AuthError {
    /// The diagnostic code: V5133 for a signing key that cannot sign, V5114 for every other
    /// cause.
    #[must_use]
    pub const fn code(&self) -> Code {
        match self {
            Self::Key { .. } => Code::V5133,
            _ => Code::V5114,
        }
    }

    /// Whether the token endpoint refused the grant itself: 400 (RFC 6749 section 5.2, such as
    /// `invalid_grant` or `invalid_client`), 401 or 403. Asking again with the same grant gets
    /// the same answer, and may lock the account.
    #[must_use]
    pub const fn refused(&self) -> bool {
        matches!(self, Self::Rejected { status: 400 | 401 | 403, .. })
    }

    /// Whether the failure may pass by itself: the endpoint could not be reached (no route, a
    /// timeout) or answered 408, 429 or 5xx, so asking again later can succeed.
    #[must_use]
    pub const fn may_pass(&self) -> bool {
        matches!(self, Self::Unreachable { .. } | Self::Rejected { status: 408 | 429 | 500..=599, .. })
    }

    /// What the user can do about it.
    #[must_use]
    pub const fn help(&self) -> &'static str {
        match self {
            Self::Rejected { .. } => "check the client ID, the secret and the scopes the definition sends",
            Self::Unreachable { .. } => "check `tokenUrl` and that the identity server is up",
            Self::Malformed { .. } => "check `tokenUrl` points at an OAuth token endpoint",
            Self::Missing { .. } => "add the key to the definition, or a var or secret that sets it",
            Self::Unknown { .. } => "use one of the auth types in the syntax reference",
            Self::Browser { .. } => "sign in again; the browser must reach the localhost redirect",
            Self::Flow { .. } => "run the flow's steps on their own and check each one's response",
            Self::Plugin { .. } => "check `plugin` names an auth plugin in `plugins:` and run `vc plugin list`",
            Self::Challenge { .. } => {
                "pin `algorithm` and `qop` to what the server offers, or check `username`, `password` and the realm"
            }
            Self::Device { reason, .. } => reason.help(),
            Self::Key { .. } => {
                "give `key` as a PKCS#8 PEM, a PKCS#1 RSA PEM or a JWK that fits `alg`, or for HS* a secret that is not blank"
            }
        }
    }
}

/// Why a device sign-in did not complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum DeviceRefusal {
    /// Nobody is at a terminal to show the code to: a CI run, a pipe, the TUI or a server.
    #[error("no one is at a terminal to enter the code")]
    NoTerminal,
    /// The person denied it (`access_denied`).
    #[error("the sign-in was denied")]
    Denied,
    /// The code expired before anyone approved it (`expired_token`, or the deadline passed).
    #[error("the code expired before the sign-in was approved")]
    Expired,
    /// The server's user code is not safe to print: it holds a control character or is longer
    /// than 64 characters.
    #[error("the server's user code holds a control character or is longer than 64 characters")]
    UnsafeCode,
}

impl DeviceRefusal {
    /// What the user can do about it.
    #[must_use]
    pub const fn help(self) -> &'static str {
        match self {
            Self::NoTerminal => {
                "a device sign-in needs a person at a terminal: run once with `vc call` in a terminal to keep a refresh token in the keychain, or set `refreshToken` from a secret in your CI profile"
            }
            Self::Denied => "approve the sign-in when the page asks, or check the account may use this client",
            Self::Expired => "approve the sign-in before the code expires; the next run shows a new code",
            Self::UnsafeCode => {
                "check `deviceAuthorizationUrl` is the identity server's device endpoint: its `user_code` must be printable text of at most 64 characters"
            }
        }
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
