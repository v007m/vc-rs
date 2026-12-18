//! What a scorer plugin is sent, and what of its answer a report keeps (D1401): its inputs are
//! masked as a judge's are unless it is granted `redacted: false`, which skips only the rules,
//! and a secret it echoes is masked wherever the score is shown or kept.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value, json};
use vc_interfaces::VerdictStore;
use vc_model::PluginScorerOf;
use vc_testkit::MemoryVerdictStore;

use super::super::super::ScorerPlugin;
use super::super::super::entry::{Read, masked};
use super::super::super::recall::key;
use super::super::super::request::params;
use super::{SECRET, asker, decl, entry, plugin, scoring, settled};
use crate::{MaskRule, Redactor, RegexRule};

const EMAIL: &str = "grace@example.com";

/// The run's redactor: the secret is a secret value, and a rule masks emails.
fn redactor() -> Redactor {
    let rules: Vec<Arc<dyn MaskRule>> = vec![Arc::new(RegexRule::new(r"[a-z]+@example\.com"))];
    let redactor = Redactor::new(&[]).with_rules(rules);
    redactor.hide_values([SECRET]);
    redactor
}

/// What a plugin granted `redacted` is sent for an entry whose `of` and `contact` key quote the
/// secret and the email, as the call's render masks them first.
async fn sent(redacted: bool) -> Value {
    let (fake, heard) = plugin(|_| Ok(json!({"score": 1})));
    let redactor = redactor();
    let of = json!(format!("{EMAIL} says {SECRET}"));
    let config = Map::from_iter([("contact".to_owned(), json!(format!("{EMAIL} {SECRET}")))]);
    let read = masked(&redactor, PluginScorerOf::Text, Read { of, config });
    let mut written = entry(0, "", Some(0.5));
    written.read = Ok(read);
    let (results, _) = settled(&asker(scoring(fake, redacted), redactor), vec![written]).await;
    assert!(results[0].passed);
    heard.try_recv().expect("the plugin was asked")
}

#[tokio::test]
async fn by_default_a_plugin_is_sent_its_inputs_masked_by_the_rules_too() {
    let params = sent(true).await;
    assert_eq!(params["of"], json!("•••• says ••••"));
    assert_eq!(params["config"], json!({"contact": "•••• ••••"}));
    let keys: Vec<&String> = params.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["config", "of", "scorer", "timeoutMs"], "nothing else is sent");
}

#[tokio::test]
async fn redacted_false_skips_only_the_rules_and_a_secret_stays_masked() {
    let params = sent(false).await;
    assert_eq!(params["of"], json!(format!("{EMAIL} says ••••")));
    assert_eq!(params["config"], json!({"contact": format!("{EMAIL} ••••")}));
    assert!(!params.to_string().contains(SECRET));
}

#[tokio::test]
async fn a_secret_in_a_plugins_answer_is_masked_in_the_report_and_the_verdict_cache() {
    let (fake, _) = plugin(|_| {
        Ok(json!({"score": 0.2, "reason": format!("quoted {SECRET}"), "categories": ["x"],
            "raw": {"echo": SECRET}}))
    });
    let cache = Arc::new(MemoryVerdictStore::new());
    let kept: Arc<dyn VerdictStore> = Arc::clone(&cache) as Arc<dyn VerdictStore>;
    let redactor = redactor();
    let shown = Redactor::new(&[]);
    shown.hide_values([SECRET]);
    let asker = asker(scoring(fake, true).with_verdicts(kept), redactor);
    let (results, _) = settled(&asker, vec![entry(0, "x", Some(0.5))]).await;
    let reported = shown.check(results[0].clone());
    let score = reported.score.unwrap();
    assert_eq!(score.reason, "quoted •••• (plugin toxicity)");
    assert!(!score.raw.to_string().contains(SECRET), "{}", score.raw);
    assert!(!reported.error.unwrap_or_default().contains(SECRET));
    let (fake, _) = plugin(|_| Ok(Value::Null));
    let scorer = ScorerPlugin::new(Arc::new(fake), decl(None, Duration::from_secs(5)), "blake3-1".to_owned());
    let params = params(scorer.decl(), (&json!("x"), &Map::new())).unwrap();
    let record = cache.get(&key(&scorer, &params)).unwrap().expect("the verdict is kept");
    assert!(!record.to_string().contains(SECRET), "the kept verdict is masked: {record}");
}
