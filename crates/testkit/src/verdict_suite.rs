use serde_json::{Value, json};
use vc_interfaces::{VerdictKey, VerdictStore};

/// Builds an empty store.
pub type MakeVerdictStore<'a> = dyn FnMut() -> Box<dyn VerdictStore> + 'a;

/// The contract every [`VerdictStore`] meets (D112). `make` builds an empty store.
pub fn verdict_store_suite(make: &mut MakeVerdictStore<'_>) {
    gives_back_what_it_kept_under_its_key(make);
    replaces_a_verdict_under_the_same_key(make);
    clears_every_verdict_and_counts_them(make);
}

/// A judge's verdict, as the executor keeps it.
fn verdict(score: f64) -> Value {
    json!({"score": score, "reason": "pass: Polite. (judges#strict)", "raw": {"judge": {"calls": 1, "cached": false}}})
}

fn get(store: &dyn VerdictStore, seed: u8) -> Option<Value> {
    let got = store.get(&VerdictKey::new([seed; 32]));
    assert!(got.is_ok(), "get failed: {got:?}");
    got.ok().flatten()
}

fn put(store: &dyn VerdictStore, seed: u8, verdict: &Value) {
    let put = store.put(&VerdictKey::new([seed; 32]), verdict);
    assert!(put.is_ok(), "put failed: {put:?}");
}

fn gives_back_what_it_kept_under_its_key(make: &mut MakeVerdictStore<'_>) {
    let store = make();
    assert_eq!(get(store.as_ref(), 1), None, "an empty store has no verdict");
    put(store.as_ref(), 1, &verdict(1.0));
    assert_eq!(get(store.as_ref(), 1), Some(verdict(1.0)));
    assert_eq!(get(store.as_ref(), 2), None, "another key misses");
}

fn replaces_a_verdict_under_the_same_key(make: &mut MakeVerdictStore<'_>) {
    let store = make();
    put(store.as_ref(), 1, &verdict(1.0));
    put(store.as_ref(), 1, &verdict(0.5));
    assert_eq!(get(store.as_ref(), 1), Some(verdict(0.5)));
}

fn clears_every_verdict_and_counts_them(make: &mut MakeVerdictStore<'_>) {
    let store = make();
    put(store.as_ref(), 1, &verdict(1.0));
    put(store.as_ref(), 2, &verdict(0.0));
    assert_eq!(store.clear().ok(), Some(2));
    assert_eq!((get(store.as_ref(), 1), get(store.as_ref(), 2)), (None, None));
    assert_eq!(store.clear().ok(), Some(0));
}
