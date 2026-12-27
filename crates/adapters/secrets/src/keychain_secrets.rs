//! The `keychain` secrets provider (D1688): the Scratch Pad's secrets, one OS keychain entry
//! each under one service, the account being the secret's name.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use vc_interfaces::{Keychain, SecretError, SecretProvider, SecretQuery, Secrets};

/// The one keychain service every Scratch Pad secret is kept under (D1688).
pub const SCRATCHPAD_SERVICE: &str = "io.github.v007m.vibranium.scratchpad";

/// The provider's name in messages.
const PROVIDER: &str = "keychain";

/// Secrets read from the OS keychain through the [`Keychain`] port.
#[derive(Clone)]
pub struct KeychainSecrets {
    keychain: Option<Arc<dyn Keychain>>,
    service: String,
}

impl KeychainSecrets {
    /// The secrets kept under `service`; with no keychain every load is
    /// [`SecretError::Unavailable`].
    #[must_use]
    pub fn new(keychain: Option<Arc<dyn Keychain>>, service: &str) -> Self {
        Self { keychain, service: service.to_owned() }
    }
}

impl fmt::Debug for KeychainSecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeychainSecrets").field("service", &self.service).finish_non_exhaustive()
    }
}

#[async_trait]
impl SecretProvider for KeychainSecrets {
    async fn load(&self, query: &SecretQuery) -> Result<Secrets, SecretError> {
        let keychain = self.keychain.clone().ok_or_else(|| unavailable("no OS keychain on this system".to_owned()))?;
        let (service, names) = (self.service.clone(), query.names.clone());
        let read = tokio::task::spawn_blocking(move || {
            let mut secrets = Secrets::new();
            for name in names {
                match keychain.get(&service, &name) {
                    Ok(Some(secret)) => secrets.insert(name, secret),
                    Ok(None) => {}
                    Err(error) => return Err(unavailable(error.to_string())),
                }
            }
            Ok(secrets)
        });
        read.await.map_err(|_| unavailable("the keychain read stopped".to_owned()))?
    }
}

fn unavailable(reason: String) -> SecretError {
    SecretError::Unavailable { provider: PROVIDER.to_owned(), reason }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vc_interfaces::{Keychain, KeychainError, Secret, SecretError, SecretProvider, SecretQuery};
    use vc_testkit::{MemoryKeychain, secret_provider_suite};

    use super::{KeychainSecrets, SCRATCHPAD_SERVICE};

    struct Broken;

    impl Keychain for Broken {
        fn get(&self, _: &str, _: &str) -> Result<Option<Secret>, KeychainError> {
            Err(KeychainError::new("locked"))
        }
        fn set(&self, _: &str, _: &str, _: &Secret) -> Result<(), KeychainError> {
            Err(KeychainError::new("locked"))
        }
        fn delete(&self, _: &str, _: &str) -> Result<(), KeychainError> {
            Err(KeychainError::new("locked"))
        }
    }

    #[tokio::test]
    async fn keychain_secrets_meet_the_secret_provider_contract() {
        secret_provider_suite(&mut |values| {
            let keychain = MemoryKeychain::new();
            for (name, value) in values {
                keychain.set(SCRATCHPAD_SERVICE, name, &Secret::new(*value)).unwrap();
            }
            Box::new(KeychainSecrets::new(Some(Arc::new(keychain)), SCRATCHPAD_SERVICE))
        })
        .await;
    }

    #[tokio::test]
    async fn only_its_own_service_is_read_and_a_missing_name_is_left_out() {
        let keychain = MemoryKeychain::new();
        keychain.set("another.app", "TOKEN", &Secret::new("theirs")).unwrap();
        keychain.set(SCRATCHPAD_SERVICE, "KEY", &Secret::new("ours")).unwrap();
        let provider = KeychainSecrets::new(Some(Arc::new(keychain)), SCRATCHPAD_SERVICE);
        let loaded = provider.load(&SecretQuery::new(["TOKEN", "KEY"])).await.unwrap();
        assert_eq!((loaded.get("TOKEN").is_none(), loaded.get("KEY").map(Secret::expose)), (true, Some("ours")));
    }

    #[tokio::test]
    async fn a_failing_or_missing_keychain_is_unavailable() {
        for provider in [KeychainSecrets::new(Some(Arc::new(Broken)), "s"), KeychainSecrets::new(None, "s")] {
            let failed = provider.load(&SecretQuery::new(["KEY"])).await.unwrap_err();
            assert!(
                matches!(failed, SecretError::Unavailable { ref provider, .. } if provider == "keychain"),
                "{failed}"
            );
        }
    }
}
