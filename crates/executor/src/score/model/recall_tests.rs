use serde_json::{Value, json};
use vc_interfaces::{VerdictKey, VerdictStore};
use vc_testkit::MemoryVerdictStore;

use super::{recalled, remember};
use crate::Redactor;
use crate::score::Scored;

const SECRET: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";

fn key() -> VerdictKey {
    VerdictKey::new([3; 32])
}

async fn kept(scored: &Scored) -> (MemoryVerdictStore, Option<Value>) {
    let (store, redactor) = (MemoryVerdictStore::new(), Redactor::new(&[]));
    redactor.hide_values([SECRET]);
    remember(Some(&store), &key(), (scored, &redactor)).await;
    let record = store.get(&key()).unwrap();
    (store, record)
}

#[tokio::test]
async fn a_value_is_kept_masked_and_read_back_marked_cached() {
    let raw = json!({"judge": {"api": "judges#strict", "cached": false, "samples": [{"critique": SECRET}]}});
    let scored = Scored::Value { score: 0.75, reason: format!("pass: {SECRET} (judges#strict)"), raw };
    let (store, record) = kept(&scored).await;
    assert!(!record.unwrap().to_string().contains(SECRET), "a secret the critique quotes is masked");
    let Some(Scored::Value { score, reason, raw }) = recalled(Some(&store), &key()) else { panic!("a hit") };
    assert_eq!((score, reason.as_str()), (0.75, "pass: •••• (judges#strict)"));
    assert_eq!((&raw["judge"]["cached"], &raw["judge"]["api"]), (&json!(true), &json!("judges#strict")));
}

#[tokio::test]
async fn an_unknown_is_kept_and_an_error_never_is() {
    let unknown = Scored::Unknown { reason: "unknown (judges#strict)".to_owned(), raw: json!({"judge": {}}) };
    let (store, _) = kept(&unknown).await;
    let recalled = recalled(Some(&store), &key());
    assert_eq!(recalled, Some(Scored::Unknown { reason: unknown_reason(), raw: json!({"judge": {"cached": true}}) }));
    let (_, record) = kept(&Scored::Error("`judges#strict`: it answered 500".to_owned())).await;
    assert_eq!(record, None);
}

#[tokio::test]
async fn without_a_store_or_a_kept_verdict_it_misses() {
    assert_eq!(recalled(None, &key()), None);
    assert_eq!(recalled(Some(&MemoryVerdictStore::new()), &key()), None);
    let store = MemoryVerdictStore::new();
    store.put(&key(), &json!({"reason": "no score"})).unwrap();
    assert_eq!(recalled(Some(&store), &key()), None, "a record it cannot read is a miss");
}

fn unknown_reason() -> String {
    "unknown (judges#strict)".to_owned()
}
