//! Refresh tokens kept in the keychain between runs, under the service `vibranium` and the
//! account `<auth>@<clientId>`, for the sign-ins that need a person.

use std::sync::Arc;

use vc_interfaces::{AuthError, AuthRequest, Credentials, Keychain, Secret};

use crate::token::{TokenEndpoint, required};

/// The keychain service the refresh tokens are kept under.
const SERVICE: &str = "vibranium";

/// The keychain, when there is one, and the account a definition's refresh token is kept under.
#[derive(Clone)]
pub struct Kept {
    keychain: Option<Arc<dyn Keychain>>,
}

impl Kept {
    /// Tokens kept in `keychain`, or nowhere when there is none.
    pub const fn new(keychain: Option<Arc<dyn Keychain>>) -> Self {
        Self { keychain }
    }

    /// The account `request`'s refresh token is kept under: `<auth>@<clientId>`.
    ///
    /// # Errors
    ///
    /// [`AuthError::Missing`] when the definition has no `clientId`.
    pub fn account(request: &AuthRequest) -> Result<String, AuthError> {
        Ok(format!("{}@{}", request.auth, required(request, "clientId")?))
    }

    /// Credentials from the kept refresh token through `endpoint`, or `None` when none is kept
    /// or the server refused it, which is then forgotten. A failure that may pass keeps the
    /// token.
    pub async fn refreshed(
        &self,
        endpoint: &TokenEndpoint,
        (request, account): (&AuthRequest, &str),
    ) -> Result<Option<Credentials>, AuthError> {
        let Some(keychain) = self.keychain.as_ref() else { return Ok(None) };
        let Some(kept) = keychain.get(SERVICE, account).ok().flatten() else { return Ok(None) };
        let grant = [("grant_type", "refresh_token"), ("refresh_token", kept.expose())];
        match endpoint.token(request, &grant).await {
            Ok(token) => {
                self.keep(account, token.refresh.as_deref());
                Ok(Some(token.hiding_refresh()))
            }
            Err(error) if error.refused() => {
                let _ = keychain.delete(SERVICE, account);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Keeps `refresh` under `account`, when there is a keychain and a token.
    pub fn keep(&self, account: &str, refresh: Option<&str>) {
        if let (Some(keychain), Some(refresh)) = (&self.keychain, refresh) {
            let _ = keychain.set(SERVICE, account, &Secret::new(refresh));
        }
    }
}
