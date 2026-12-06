//! The OS keychain over `keyring-core` and one native store per system: Keychain Services on
//! macOS, the Credential Manager on Windows, the kernel keyutils session keyring on Linux.

use std::fmt;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use keyring_core::{CredentialStore, Entry, Error};
use vc_interfaces::{Keychain, KeychainError, Secret};

/// How long one keychain call may wait: a locked macOS keychain asks for consent on a prompt that
/// a headless session never shows, and the call would otherwise wait for ever.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// A [`Keychain`] over a `keyring-core` credential store: the platform's, or any other.
///
/// Each call runs on its own thread and waits at most [`ANSWER_WITHIN`]. A call that does not
/// answer is an error and its thread is left behind: the process is a CLI and ends soon after.
#[derive(Clone)]
pub struct OsKeychain {
    store: Arc<CredentialStore>,
    timeout: Duration,
}

impl OsKeychain {
    /// The platform's keychain: the store of the system this was built for.
    ///
    /// # Errors
    ///
    /// [`KeychainError`] when this system has none, so the caller goes without.
    pub fn platform() -> Result<Self, KeychainError> {
        native().map(Self::new)
    }

    /// A keychain over `store`.
    #[must_use]
    pub fn new(store: Arc<CredentialStore>) -> Self {
        Self { store, timeout: ANSWER_WITHIN }
    }

    /// The same keychain waiting `timeout` for each call.
    #[must_use]
    pub fn with_timeout(self, timeout: Duration) -> Self {
        Self { timeout, ..self }
    }

    /// `work` on the entry for `service` and `account`, on a thread that is given up after the timeout.
    fn on_entry<T, F>(&self, (service, account): (&str, &str), work: F) -> Result<T, KeychainError>
    where
        T: Send + 'static,
        F: FnOnce(Entry) -> Result<T, KeychainError> + Send + 'static,
    {
        let (store, service, account) = (Arc::clone(&self.store), service.to_owned(), account.to_owned());
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let built = store.build(&service, &account, None).map_err(|failure| error(&failure));
            let _ = sender.send(built.and_then(work));
        });
        receiver.recv_timeout(self.timeout).unwrap_or_else(|_| {
            Err(KeychainError::new(format!("the OS keychain did not answer within {}s", self.timeout.as_secs().max(1))))
        })
    }
}

impl fmt::Debug for OsKeychain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OsKeychain").field("store", &self.store.vendor()).field("timeout", &self.timeout).finish()
    }
}

impl Keychain for OsKeychain {
    fn get(&self, service: &str, account: &str) -> Result<Option<Secret>, KeychainError> {
        self.on_entry((service, account), |entry| match entry.get_password() {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(failure) => Err(error(&failure)),
        })
    }

    fn set(&self, service: &str, account: &str, secret: &Secret) -> Result<(), KeychainError> {
        let value = secret.expose().to_owned();
        self.on_entry((service, account), move |entry| entry.set_password(&value).map_err(|failure| error(&failure)))
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), KeychainError> {
        self.on_entry((service, account), |entry| match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(failure) => Err(error(&failure)),
        })
    }
}

/// Keychain Services, in the user's login keychain.
#[cfg(target_os = "macos")]
fn native() -> Result<Arc<CredentialStore>, KeychainError> {
    let store = apple_native_keyring_store::keychain::Store::new().map_err(|failure| error(&failure))?;
    Ok(store)
}

/// The Windows Credential Manager.
#[cfg(target_os = "windows")]
fn native() -> Result<Arc<CredentialStore>, KeychainError> {
    let store = windows_native_keyring_store::Store::new().map_err(|failure| error(&failure))?;
    Ok(store)
}

/// The kernel keyutils session keyring: it lasts for the login session only.
#[cfg(target_os = "linux")]
fn native() -> Result<Arc<CredentialStore>, KeychainError> {
    let store = linux_keyutils_keyring_store::Store::new().map_err(|failure| error(&failure))?;
    Ok(store)
}

/// No store is built for this system.
#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn native() -> Result<Arc<CredentialStore>, KeychainError> {
    Err(KeychainError::new("no keychain on this system"))
}

/// The keychain's error as a reason. No variant's message holds the secret: a badly encoded
/// one is reported without its bytes.
fn error(failure: &Error) -> KeychainError {
    KeychainError::new(failure.to_string())
}

#[cfg(test)]
#[path = "keychain_tests.rs"]
mod tests;
