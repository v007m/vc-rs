use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use vc_interfaces::Secrets;
use vc_testkit::FakePlugin;

use super::super::ScorerPlugin;
use super::super::drive::tests::{decl, manifest};
use super::key;

fn scorer(integrity: &str) -> ScorerPlugin {
    let decl = decl(None, Duration::from_secs(5));
    let host = FakePlugin::new(manifest(decl.clone()), &Secrets::new());
    ScorerPlugin::new(Arc::new(host), decl, integrity.to_owned())
}

#[test]
fn the_key_follows_what_is_scored_and_the_plugins_files_never_the_timeout() {
    let params = json!({"scorer": "toxicity", "of": "hi", "config": {}, "timeoutMs": 5000});
    let base = key(&scorer("blake3-1"), &params);
    let later = json!({"scorer": "toxicity", "of": "hi", "config": {}, "timeoutMs": 9000});
    assert_eq!(base, key(&scorer("blake3-1"), &later), "the timeout does not change the verdict");
    assert_ne!(base, key(&scorer("blake3-2"), &params), "a changed plugin reads no older verdict");
    let other = json!({"scorer": "toxicity", "of": "bye", "config": {}, "timeoutMs": 5000});
    assert_ne!(base, key(&scorer("blake3-1"), &other));
}
