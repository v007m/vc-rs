use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::json;
use vc_interfaces::{AuthError, Credentials};

use super::{Lease, TokenCache};

fn counting(
    calls: &Arc<AtomicUsize>,
    lifetime: Option<Duration>,
) -> impl Fn() -> std::future::Ready<Result<Credentials, AuthError>> {
    let calls = Arc::clone(calls);
    move || {
        let turn = calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Ok(Credentials::header("authorization", format!("Bearer t{turn}")).expiring(lifetime)))
    }
}

fn token(credentials: &Credentials) -> &str {
    credentials.headers[0].1.expose()
}

#[test]
fn keys_depend_on_every_part_and_on_the_run_key_and_never_show_bytes() {
    let cache = TokenCache::new([1; 32]);
    let key = cache.key("svc", &json!({"user": "ada"}), &json!({"clientId": "shop"}));
    assert_eq!(key, cache.key("svc", &json!({"user": "ada"}), &json!({"clientId": "shop"})));
    assert_ne!(key, cache.key("svc", &json!({"user": "bob"}), &json!({"clientId": "shop"})));
    assert_ne!(key, cache.key("other", &json!({"user": "ada"}), &json!({"clientId": "shop"})));
    assert_ne!(key, cache.key("svc", &json!({"user": "ada"}), &json!({"clientId": "web"})));
    assert_ne!(key, TokenCache::new([2; 32]).key("svc", &json!({"user": "ada"}), &json!({"clientId": "shop"})));
    assert_ne!(key, TokenCache::default().key("svc", &json!({"user": "ada"}), &json!({"clientId": "shop"})));
    assert_eq!(format!("{key:?}"), "AuthKey(..)");
    assert_eq!(format!("{:?}", Lease::new(key)), "Lease { .. }");
    assert!(!format!("{cache:?}").contains("svc"));
}

#[test]
fn a_joined_key_changes_with_its_source() {
    let cache = TokenCache::new([1; 32]);
    let key = cache.key("orders", &json!({}), &json!({}));
    let (other, source) = (cache.key("svc", &json!({}), &json!({})), cache.key("user", &json!({}), &json!({})));
    assert_eq!(cache.joined(key, source), cache.joined(key, source));
    assert_ne!(cache.joined(key, source), cache.joined(key, other), "a different source is another key");
    assert_ne!(cache.joined(key, source), key);
}

#[tokio::test(start_paused = true)]
async fn stale_in_counts_down_to_the_held_credentials_going_stale() {
    let cache = TokenCache::new([0; 32]);
    let key = cache.key("svc", &json!({}), &json!({}));
    assert_eq!(cache.stale_in(key), None, "nothing is held");
    let calls = Arc::new(AtomicUsize::new(0));
    cache
        .get(&Lease::new(key), Duration::from_secs(10), counting(&calls, Some(Duration::from_secs(70))))
        .await
        .unwrap();
    assert_eq!(cache.stale_in(key), Some(Duration::from_secs(60)));
    tokio::time::advance(Duration::from_secs(15)).await;
    assert_eq!(cache.stale_in(key), Some(Duration::from_secs(45)));
    let forever = cache.key("forever", &json!({}), &json!({}));
    cache.get(&Lease::new(forever), Duration::ZERO, counting(&calls, None)).await.unwrap();
    assert_eq!(cache.stale_in(forever), None, "credentials that never expire never go stale");
}

#[tokio::test]
async fn concurrent_requests_share_one_fetch() {
    let cache = Arc::new(TokenCache::new([0; 32]));
    let calls = Arc::new(AtomicUsize::new(0));
    let key = cache.key("svc", &json!({}), &json!({}));
    let fetch = counting(&calls, None);
    let (one, other) = (Lease::new(key), Lease::new(key));
    let (first, second) =
        tokio::join!(cache.get(&one, Duration::ZERO, &fetch), cache.get(&other, Duration::ZERO, &fetch));
    assert_eq!((token(&first.unwrap()), token(&second.unwrap())), ("Bearer t0", "Bearer t0"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn credentials_are_fetched_again_once_within_refresh_before_of_expiry() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
    let fetch = counting(&calls, Some(Duration::from_secs(150)));
    let refresh = Duration::from_secs(60);
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0");
    tokio::time::advance(Duration::from_secs(89)).await;
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0");
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t1");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_token_living_no_longer_than_refresh_before_is_refreshed_at_half_its_life() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
    let fetch = counting(&calls, Some(Duration::from_secs(40)));
    let refresh = Duration::from_secs(60);
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0");
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one fetch for the first use, not two");
    tokio::time::advance(Duration::from_secs(19)).await;
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0");
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t1");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn the_request_that_fetched_a_credential_uses_it_however_short_its_life() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
    let fetch = counting(&calls, Some(Duration::ZERO));
    assert_eq!(token(&cache.get(&lease, Duration::from_secs(60), &fetch).await.unwrap()), "Bearer t0");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        token(&cache.get(&lease, Duration::from_secs(60), &fetch).await.unwrap()),
        "Bearer t1",
        "stale for the next"
    );
}

#[tokio::test]
async fn a_failure_that_may_pass_is_not_kept_so_the_next_request_fetches_again() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
    let fail = || {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Err(AuthError::Rejected { auth: "svc".into(), status: 503 }))
    };
    assert!(cache.get(&lease, Duration::ZERO, &fail).await.is_err());
    assert!(cache.get(&lease, Duration::ZERO, &fail).await.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 2, "each request after a failure fetches again");
    let fetch = counting(&calls, None);
    assert_eq!(token(&cache.get(&lease, Duration::ZERO, &fetch).await.unwrap()), "Bearer t2");
    assert_eq!(token(&cache.get(&lease, Duration::ZERO, &fetch).await.unwrap()), "Bearer t2", "a success is kept");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_refused_login_is_kept_for_the_run_so_it_is_not_retried() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
    let refuse = || {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Err(AuthError::Rejected { auth: "svc".into(), status: 401 }))
    };
    let refused = Some(AuthError::Rejected { auth: "svc".into(), status: 401 });
    assert_eq!(cache.get(&lease, Duration::ZERO, &refuse).await.err(), refused);
    assert_eq!(cache.get(&lease, Duration::ZERO, &refuse).await.err(), refused);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the second request shares the kept refusal");
}

#[tokio::test]
async fn a_request_drops_only_the_credentials_it_used() {
    let cache = TokenCache::new([0; 32]);
    let calls = Arc::new(AtomicUsize::new(0));
    let key = cache.key("svc", &json!({}), &json!({}));
    let fetch = counting(&calls, None);
    let (one, other) = (Lease::new(key), Lease::new(key));
    assert_eq!(token(&cache.get(&one, Duration::ZERO, &fetch).await.unwrap()), "Bearer t0");
    assert_eq!(token(&cache.get(&other, Duration::ZERO, &fetch).await.unwrap()), "Bearer t0");
    cache.invalidate(&one);
    assert_eq!(token(&cache.get(&one, Duration::ZERO, &fetch).await.unwrap()), "Bearer t1");
    cache.invalidate(&other);
    assert_eq!(token(&cache.get(&other, Duration::ZERO, &fetch).await.unwrap()), "Bearer t1", "t1 is not t0");
    cache.invalidate(&Lease::new(key));
    assert_eq!(token(&cache.get(&other, Duration::ZERO, &fetch).await.unwrap()), "Bearer t1", "it held nothing");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn a_lifetime_past_a_year_is_held_for_a_year_and_then_fetched_again() {
    let year = Duration::from_hours(365 * 24);
    let just_before = Duration::from_secs(365 * 24 * 60 * 60 - 61);
    for lifetime in [Duration::from_secs(u64::MAX), Duration::MAX, year + Duration::from_secs(1)] {
        let cache = TokenCache::new([0; 32]);
        let calls = Arc::new(AtomicUsize::new(0));
        let lease = Lease::new(cache.key("svc", &json!({}), &json!({})));
        let fetch = counting(&calls, Some(lifetime));
        let refresh = Duration::from_secs(60);
        assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0");
        tokio::time::advance(just_before).await;
        assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t0", "{lifetime:?}");
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(token(&cache.get(&lease, refresh, &fetch).await.unwrap()), "Bearer t1", "{lifetime:?}");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
