//! Opening the user's browser, for `oauth2AuthorizationCode` sign-in, and showing a device
//! sign-in's code to the person at the terminal, for `oauth2DeviceCode` (D1541).

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;

use crate::Secret;

/// Opens a URL in the user's browser. Tests fake it by following the redirect themselves.
#[async_trait]
pub trait Browser: Send + Sync {
    /// Opens `url`.
    ///
    /// # Errors
    ///
    /// [`BrowserError`] when no browser could be started.
    async fn open(&self, url: &str) -> Result<(), BrowserError>;

    /// Shows `code` to the person signing in. Refused by default: only a host with a person at
    /// a terminal shows one, so a run nobody watches fails instead of waiting.
    ///
    /// # Errors
    ///
    /// [`BrowserError`] when this host cannot show a code.
    async fn show_code(&self, code: &DeviceCode) -> Result<(), BrowserError> {
        let _ = code;
        Err(BrowserError::new("nobody is at a terminal to show a sign-in code to"))
    }
}

/// The longest user code shown, in characters; RFC 8628 codes are about 8.
const MOST_USER_CODE_CHARS: usize = 64;

/// A device sign-in's code and where to enter it (RFC 8628 section 3.2). `Debug` hides the code.
#[derive(Clone)]
#[non_exhaustive]
pub struct DeviceCode {
    /// The auth definition's ID.
    pub auth: String,
    /// The code the person enters.
    pub user_code: Secret,
    /// Where they enter it.
    pub verification_uri: String,
    /// A URI that holds the code already, when the server gives one.
    pub verification_uri_complete: Option<String>,
    /// How long the code holds.
    pub expires_in: Duration,
}

impl DeviceCode {
    /// The code `user_code` for `auth`, entered at `uri` within `expires_in`.
    #[must_use]
    pub fn new(auth: impl Into<String>, user_code: Secret, (uri, expires_in): (impl Into<String>, Duration)) -> Self {
        let (auth, verification_uri) = (auth.into(), uri.into());
        Self { auth, user_code, verification_uri, verification_uri_complete: None, expires_in }
    }

    /// This code, with the URI that holds it already.
    #[must_use]
    pub fn completed_at(self, uri: impl Into<String>) -> Self {
        Self { verification_uri_complete: Some(uri.into()), ..self }
    }

    /// Whether the user code is safe to print on a terminal: at most 64 characters and no C0
    /// or C1 control character (ESC included), so a hostile server cannot send escape sequences.
    #[must_use]
    pub fn showable(&self) -> bool {
        let code = self.user_code.expose();
        code.chars().count() <= MOST_USER_CODE_CHARS && !code.chars().any(char::is_control)
    }
}

impl fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCode")
            .field("auth", &self.auth)
            .field("verification_uri", &self.verification_uri)
            .field("expires_in", &self.expires_in)
            .finish_non_exhaustive()
    }
}

/// Why the browser could not be opened.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("cannot open a browser: {reason}")]
#[non_exhaustive]
pub struct BrowserError {
    /// What went wrong.
    pub reason: String,
}

impl BrowserError {
    /// An error for `reason`.
    #[must_use]
    pub fn new(reason: impl Into<String>) -> Self {
        Self { reason: reason.into() }
    }
}
