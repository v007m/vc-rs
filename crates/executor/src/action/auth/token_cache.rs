//! The run's token cache: one write-once slot per auth key, so requests that need the same
//! credentials at the same moment wait for one fetch (D113, D168), and the server challenges
//! a signer answers, per auth key and origin, with the count of their uses (D1534).
#![expect(
    clippy::disallowed_types,
    reason = "the token cache is one of the three places shared mutable state is allowed; the lock is never held across an await"
)]

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::OnceCell;
use tokio::time::Instant;
use vc_interfaces::{AuthError, Challenge, Credentials, NonceUse};

/// What a slot holds: the credentials (or why there are none) and when they go stale.
#[derive(Clone)]
struct Cached {
    result: Result<Credentials, AuthError>,
    stale_at: Option<Instant>,
}

impl Cached {
    fn stale(&self) -> bool {
        self.stale_at.is_some_and(|at| Instant::now() >= at)
    }
}

type Slot = Arc<OnceCell<Cached>>;

/// A challenge held for one auth key and origin, and how many requests have answered it. A
/// challenge that cannot be answered is never held: it fails only the call that got it (D1555).
struct Nonce {
    challenge: Arc<Challenge>,
    used: AtomicU32,
}

/// Where a challenge applies: the auth's key and the origin (`scheme://host[:port]`).
type NonceKey = (AuthKey, String);

/// The cache key of one auth with its resolved vars and settings: a BLAKE3 hash keyed with a
/// random per-run key, so no plain hash of a secret value ever exists (D168).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct AuthKey([u8; 32]);

impl fmt::Debug for AuthKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthKey(..)")
    }
}

/// The slot one call last took its credentials from, so that a `refreshOn` response drops
/// that slot and never one another request has filled again since (compare-and-invalidate).
///
/// It also holds why the challenge the call got cannot be answered, if it got one that cannot,
/// so that only this call fails with it (D1555).
pub struct Lease {
    key: AuthKey,
    held: Mutex<Option<Slot>>,
    refused: Mutex<Option<AuthError>>,
}

impl fmt::Debug for Lease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lease").finish_non_exhaustive()
    }
}

impl Lease {
    /// A lease on the credentials for `key` that holds no slot yet.
    #[must_use]
    pub fn new(key: AuthKey) -> Self {
        Self { key, held: Mutex::default(), refused: Mutex::default() }
    }

    fn hold(&self, slot: Slot) {
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) = Some(slot);
    }

    fn held(&self) -> Option<Slot> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The key the lease is on.
    #[must_use]
    pub const fn key(&self) -> AuthKey {
        self.key
    }

    /// The credentials the lease last took, if they were fetched: a synchronous look, for a
    /// retry policy deciding on a response.
    #[must_use]
    pub fn credentials(&self) -> Option<Credentials> {
        self.held()?.get()?.result.clone().ok()
    }

    /// Records why the challenge this call got cannot be answered, so the call fails with it.
    pub fn refuse(&self, error: AuthError) {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
    }

    /// Why the challenge this call got cannot be answered, if it got one that cannot.
    #[must_use]
    pub fn refused(&self) -> Option<AuthError> {
        self.refused.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The run's credentials by [`AuthKey`]. The map's lock is only ever held to find or replace a
/// slot, never across an `await`; each slot is filled once by the first request that needs it.
pub struct TokenCache {
    key: [u8; 32],
    slots: Mutex<HashMap<AuthKey, Slot>>,
    nonces: Mutex<HashMap<NonceKey, Arc<Nonce>>>,
}

impl fmt::Debug for TokenCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenCache").finish_non_exhaustive()
    }
}

impl Default for TokenCache {
    fn default() -> Self {
        Self::new(random_key())
    }
}

impl TokenCache {
    /// A cache hashing with `key`.
    #[must_use]
    pub fn new(key: [u8; 32]) -> Self {
        Self { key, slots: Mutex::default(), nonces: Mutex::default() }
    }

    /// The key of auth `id` with its resolved `vars` and `settings`.
    #[must_use]
    pub fn key(&self, id: &str, vars: &Value, settings: &Value) -> AuthKey {
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        for part in [Value::from(id), vars.clone(), settings.clone()] {
            let bytes = part.to_string();
            hasher.update(&u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes());
            hasher.update(bytes.as_bytes());
        }
        AuthKey(*hasher.finalize().as_bytes())
    }

    /// `key` joined with `source`'s, for an auth that takes a token from another: the two
    /// are fetched again together.
    #[must_use]
    pub fn joined(&self, key: AuthKey, source: AuthKey) -> AuthKey {
        let mut hasher = blake3::Hasher::new_keyed(&self.key);
        hasher.update(&key.0);
        hasher.update(&source.0);
        AuthKey(*hasher.finalize().as_bytes())
    }

    /// How long until the credentials held for `key` go stale; `None` when none are held or
    /// they never do.
    #[must_use]
    pub fn stale_in(&self, key: AuthKey) -> Option<Duration> {
        let slot = self.lock().get(&key).cloned()?;
        let at = slot.get()?.stale_at?;
        Some(at.saturating_duration_since(Instant::now()))
    }

    /// The credentials for the lease's key, fetched once with `fetch` and again once they are within
    /// `refresh_before`, capped at half their lifetime, of expiring (D193). The request that
    /// fetched them always uses them, however short their life. `lease` holds the slot they
    /// came from.
    ///
    /// # Errors
    ///
    /// The error `fetch` gave. A refusal, like any failure that will not pass, is kept for the
    /// run, so requests do not each retry a login and lock the account. A failure that may pass
    /// ([`AuthError::may_pass`]) is shared with the requests already waiting on that fetch but
    /// not kept: the next request fetches again.
    pub async fn get<F, Fut>(&self, lease: &Lease, refresh_before: Duration, fetch: F) -> Result<Credentials, AuthError>
    where
        F: Fn() -> Fut + Sync,
        Fut: Future<Output = Result<Credentials, AuthError>> + Send,
    {
        let fetched = AtomicBool::new(false);
        let fill = || async {
            fetched.store(true, Ordering::Relaxed);
            cached(fetch().await, refresh_before)
        };
        let mut slot = self.slot(lease.key);
        if slot.get_or_init(fill).await.stale() && !fetched.load(Ordering::Relaxed) {
            self.replace(lease.key, &slot);
            slot = self.slot(lease.key);
        }
        let result = slot.get_or_init(fill).await.result.clone();
        if result.as_ref().is_err_and(AuthError::may_pass) {
            self.replace(lease.key, &slot);
        }
        lease.hold(slot);
        result
    }

    /// Forgets the credentials `lease` last took, so the next request fetches them again,
    /// unless another request has already fetched them again since.
    pub fn invalidate(&self, lease: &Lease) {
        if let Some(held) = lease.held() {
            self.replace(lease.key, &held);
        }
    }

    /// Holds `challenge` for `key` at `origin`, replacing the one held, its count from 0.
    pub fn remember(&self, key: AuthKey, origin: &str, challenge: Challenge) {
        let nonce = Nonce { challenge: Arc::new(challenge), used: AtomicU32::new(0) };
        self.nonces().insert((key, origin.to_owned()), Arc::new(nonce));
    }

    /// The challenge held for `key` at `origin`, if any.
    #[must_use]
    pub fn challenge(&self, key: AuthKey, origin: &str) -> Option<Arc<Challenge>> {
        let held = self.nonces().get(&(key, origin.to_owned())).cloned()?;
        Some(Arc::clone(&held.challenge))
    }

    /// The next use of the challenge held for `key` at `origin`, counted so that requests at the
    /// same moment get distinct counts.
    #[must_use]
    pub fn nonce_use(&self, key: AuthKey, origin: &str) -> Option<NonceUse> {
        let held = self.nonces().get(&(key, origin.to_owned())).cloned()?;
        let count = held.used.fetch_add(1, Ordering::SeqCst).saturating_add(1);
        Some(NonceUse::new(Arc::clone(&held.challenge), count))
    }

    fn nonces(&self) -> std::sync::MutexGuard<'_, HashMap<NonceKey, Arc<Nonce>>> {
        self.nonces.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slot(&self, key: AuthKey) -> Slot {
        Arc::clone(self.lock().entry(key).or_default())
    }

    /// Drops `stale` unless another request has already replaced it.
    fn replace(&self, key: AuthKey, stale: &Slot) {
        let mut slots = self.lock();
        if slots.get(&key).is_some_and(|current| Arc::ptr_eq(current, stale)) {
            slots.remove(&key);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<AuthKey, Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The longest a token is held, whatever lifetime its issuer gives it (D312).
const MAX_TOKEN_LIFETIME: Duration = Duration::from_hours(365 * 24);

/// `result` with when it goes stale: its lifetime, at most [`MAX_TOKEN_LIFETIME`], less
/// `refresh_before`. A time past what the clock can hold is now, so it is fetched again.
fn cached(result: Result<Credentials, AuthError>, refresh_before: Duration) -> Cached {
    let lifetime = result.as_ref().ok().and_then(|credentials| credentials.expires_in);
    let stale_at = lifetime.map(|lifetime| {
        let lifetime = lifetime.min(MAX_TOKEN_LIFETIME);
        let now = Instant::now();
        now.checked_add(lifetime.saturating_sub(refresh_before.min(lifetime / 2))).unwrap_or(now)
    });
    Cached { result, stale_at }
}

/// A key from the process's random hasher seeds: unpredictable, and never written anywhere.
fn random_key() -> [u8; 32] {
    let state = RandomState::new();
    let mut key = [0; 32];
    for (index, chunk) in key.as_chunks_mut::<8>().0.iter_mut().enumerate() {
        chunk.copy_from_slice(&state.hash_one(index).to_le_bytes());
    }
    key
}

#[cfg(test)]
#[path = "token_cache_tests.rs"]
mod tests;
