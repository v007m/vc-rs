use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use async_trait::async_trait;
use indexmap::IndexMap;
use serde_json::{Map, Number, Value, json};
use vc_interfaces::{
    PluginError, PluginHost, PluginKind, PluginManifest, PluginPermissions, PluginScorer, Secrets, VerdictStore,
};
use vc_model::{
    AiBudget, CheckResult, Failure, PluginScoreRef, PluginScorerOf, ScoreSpec, ScorerName, TemplateValue, Verdict,
};
use vc_testkit::{FakePlugin, MemoryVerdictStore};

use super::super::entry::{Entry, Read};
use super::super::{PluginScorers, ScorerPlugin};
use super::Asker;
use crate::score::testing::pending;
use crate::score::{Budget, ModelScoring};
use crate::{HostLimits, Redactor};

pub const SECRET: &str = "Kd4R-8wNq-Yb6T-2hVz-Jc5M";

pub fn decl(threshold: Option<f64>, timeout: Duration) -> PluginScorer {
    PluginScorer {
        name: "toxicity".to_owned(),
        of: PluginScorerOf::Text,
        threshold: threshold.and_then(Number::from_f64),
        timeout,
        cache: true,
        schema: json!({}),
    }
}

pub fn manifest(decl: PluginScorer) -> PluginManifest {
    PluginManifest {
        id: "toxicity".to_owned(),
        version: "0.1.0".to_owned(),
        kind: PluginKind::Scorer,
        command: "python3".to_owned(),
        args: Vec::new(),
        permissions: PluginPermissions::default(),
        types: Vec::new(),
        scorers: vec![decl],
        formats: Vec::new(),
    }
}

/// A plugin answering `scorer/score` with `answer`, sending each params it is given to `seen`.
pub fn plugin(
    answer: impl Fn(&Value) -> Result<Value, PluginError> + Send + Sync + 'static,
) -> (FakePlugin, mpsc::Receiver<Value>) {
    let (seen, heard) = mpsc::channel();
    let fake = FakePlugin::new(manifest(decl(None, Duration::from_secs(5))), &Secrets::new()).on(
        "scorer/score",
        move |params, _| {
            drop(seen.send(params.clone()));
            answer(params)
        },
    );
    (fake, heard)
}

/// Scoring with `host` adding `toxicity`, inputs redacted as `redacted` says.
pub fn scoring(host: impl PluginHost + 'static, redacted: bool) -> ModelScoring {
    let decl = host.manifest().scorers[0].clone();
    let scorer = ScorerPlugin::new(Arc::new(host), decl, "blake3-1".to_owned()).redacted(redacted);
    ModelScoring::standard().with_plugins(PluginScorers::new().with(scorer))
}

pub fn asker(scoring: ModelScoring, redactor: Redactor) -> Asker {
    Asker::new(Some(scoring), HostLimits::spawn(8), Arc::new(redactor))
}

pub fn spec(threshold: Option<f64>) -> ScoreSpec {
    ScoreSpec {
        scorer: ScorerName::Plugin,
        of: TemplateValue::Null,
        config: IndexMap::new(),
        threshold: threshold.and_then(Number::from_f64),
        weight: 1.into(),
        model: None,
        plugin: Some(PluginScoreRef {
            plugin: "toxicity".to_owned(),
            name: "toxicity".to_owned(),
            of: PluginScorerOf::Text,
        }),
    }
}

pub fn entry(at: usize, of: &str, threshold: Option<f64>) -> Entry {
    let spec = spec(threshold);
    let plugin = spec.plugin.clone().unwrap();
    Entry { at, spec, plugin, read: Ok(Read { of: json!(of), config: Map::new() }) }
}

/// Each entry settled by `asker`, and the warnings.
pub async fn settled(asker: &Asker, entries: Vec<Entry>) -> (Vec<CheckResult>, Vec<Failure>) {
    let mut results: Vec<CheckResult> = entries.iter().map(|_| pending("the plugin scorer did not run")).collect();
    let warnings = asker.drive(entries, &mut results).await;
    (results, warnings)
}

fn verdict(result: &CheckResult) -> (Verdict, bool, Option<&str>) {
    (result.score.as_ref().unwrap().verdict, result.passed, result.code.as_deref())
}

fn reason(result: &CheckResult) -> &str {
    &result.score.as_ref().unwrap().reason
}

#[tokio::test]
async fn a_score_passes_or_fails_by_the_entrys_threshold_else_the_manifests() {
    let (fake, _) = plugin(|_| Ok(json!({"score": 0.6, "reason": "insult 0.40"})));
    let decl = decl(Some(0.7), Duration::from_secs(5));
    let host = FakePlugin::new(manifest(decl), &Secrets::new()).on("scorer/score", |_, _| Ok(json!({"score": 0.6})));
    let (results, _) = settled(&asker(scoring(host, true), Redactor::new(&[])), vec![entry(0, "hi", None)]).await;
    assert_eq!(verdict(&results[0]), (Verdict::Fail, true, None), "0.6 is under the manifest's 0.7, measured only");
    assert_eq!(results[0].expected, json!({"$gte": 0.7}));
    let (results, _) = settled(&asker(scoring(fake, true), Redactor::new(&[])), vec![entry(0, "hi", Some(0.5))]).await;
    assert_eq!(verdict(&results[0]), (Verdict::Pass, true, None));
    let score = results[0].score.as_ref().unwrap();
    assert_eq!((score.scorer.as_str(), reason(&results[0])), ("toxicity", "insult 0.40 (plugin toxicity)"));
    assert_eq!(score.raw["plugin"]["version"], json!("0.1.0"));
}

#[tokio::test]
async fn unknown_holds_with_v5147_and_error_fails_with_v5146() {
    let (fake, _) = plugin(|params| {
        Ok(if params["of"] == "unsure" { json!({"verdict": "unknown"}) } else { json!({"verdict": "error"}) })
    });
    let asker = asker(scoring(fake, true), Redactor::new(&[]));
    let (results, _) = settled(&asker, vec![entry(0, "unsure", Some(0.5)), entry(1, "broken", Some(0.5))]).await;
    assert_eq!(verdict(&results[0]), (Verdict::Unknown, true, Some("V5147")));
    assert_eq!(verdict(&results[1]), (Verdict::Error, false, Some("V5146")));
}

#[tokio::test]
async fn a_failing_plugin_is_an_error_with_its_code_never_unknown() {
    let failures = [
        PluginError::Remote {
            plugin: "toxicity".into(),
            method: "scorer/score".into(),
            code: -32_000,
            message: "no".into(),
        },
        PluginError::Crashed { plugin: "toxicity".into(), reason: "exit status: 3".into() },
        PluginError::Unconfined { plugin: "toxicity".into(), reason: "no sandbox".into() },
    ];
    for failure in failures {
        let code = failure.code();
        let (fake, _) = plugin(move |_| Err(failure.clone()));
        let (results, _) =
            settled(&asker(scoring(fake, true), Redactor::new(&[])), vec![entry(0, "x", Some(0.5))]).await;
        assert_eq!(verdict(&results[0]), (Verdict::Error, false, Some("V5146")));
        assert!(reason(&results[0]).starts_with(&format!("{code}: plugin `toxicity`")), "{}", reason(&results[0]));
        assert!(reason(&results[0]).ends_with(" (plugin toxicity)"));
    }
}

#[tokio::test]
async fn a_plugin_that_never_answers_is_an_error_at_its_timeout_not_a_hang() {
    let decl = decl(None, Duration::from_millis(30));
    let stalled = FakePlugin::new(manifest(decl), &Secrets::new()).stalling("scorer/score");
    let asker = asker(scoring(stalled, true), Redactor::new(&[]));
    let driven = tokio::time::timeout(Duration::from_secs(5), settled(&asker, vec![entry(0, "x", Some(0.5))])).await;
    let (results, _) = driven.expect("the deadline ends the score");
    assert_eq!(verdict(&results[0]), (Verdict::Error, false, Some("V5146")));
    assert!(reason(&results[0]).contains("did not answer `scorer/score` within"), "{}", reason(&results[0]));
}

#[tokio::test]
async fn an_unusable_or_missing_plugin_is_an_error_naming_why() {
    let scorers = PluginScorers::new().unusable("toxicity", ("toxicity", "it is not installed"));
    let asker = Asker::new(
        Some(ModelScoring::standard().with_plugins(scorers)),
        HostLimits::spawn(1),
        Arc::new(Redactor::new(&[])),
    );
    let (results, _) = settled(&asker, vec![entry(0, "x", Some(0.5))]).await;
    assert_eq!(verdict(&results[0]), (Verdict::Error, false, Some("V5146")));
    assert_eq!(reason(&results[0]), "V5118: plugin `toxicity` could not start: it is not installed");
    let none = Asker::new(Some(ModelScoring::standard()), HostLimits::spawn(1), Arc::new(Redactor::new(&[])));
    let (results, _) = settled(&none, vec![entry(0, "x", Some(0.5))]).await;
    assert!(reason(&results[0]).starts_with("V5118: plugin `toxicity` could not start: the run has no plugin"));
}

#[tokio::test]
async fn a_load_run_asks_no_plugin_and_its_score_is_unknown() {
    let (fake, heard) = plugin(|_| Ok(json!({"score": 1})));
    let asker = asker(scoring(fake, true).for_load(), Redactor::new(&[]));
    let (results, _) = settled(&asker, vec![entry(0, "x", Some(0.5))]).await;
    assert_eq!(verdict(&results[0]), (Verdict::Unknown, true, Some("V5147")));
    assert_eq!(reason(&results[0]), "unknown: plugin scores are not judged in a load run (plugin toxicity)");
    assert!(heard.try_recv().is_err(), "no call is sent");
}

#[tokio::test]
async fn a_reported_cost_is_spent_and_once_the_cost_is_spent_scores_are_unknown_with_v5148_once() {
    let (fake, heard) = plugin(|_| Ok(json!({"score": 1, "cost": 0.5})));
    let budget = Budget::spawn(AiBudget { cost: Some(400_000_000_000), calls: 0, ..AiBudget::default() });
    let asker = asker(scoring(fake, true).with_budget(budget), Redactor::new(&[]));
    let (results, warnings) = settled(&asker, vec![entry(0, "first", Some(0.5))]).await;
    assert_eq!((verdict(&results[0]).0, warnings.len()), (Verdict::Pass, 0), "no calls are booked: calls: 0 allows it");
    let (results, warnings) = settled(&asker, vec![entry(0, "a", Some(0.5)), entry(1, "b", Some(0.5))]).await;
    for result in &results {
        assert_eq!(verdict(result), (Verdict::Unknown, true, Some("V5147")));
        assert_eq!(result.score.as_ref().unwrap().raw["plugin"]["budgetSpent"], json!(true));
    }
    let codes: Vec<_> = warnings.iter().map(|warning| warning.code.as_deref()).collect();
    assert_eq!(codes, [Some("V5148")]);
    assert_eq!(heard.try_iter().count(), 1, "only the first score asked the plugin");
}

#[tokio::test]
async fn a_kept_verdict_is_read_back_with_no_call_and_an_error_is_never_kept() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let (fake, _) = plugin(move |params| {
        let call = counted.fetch_add(1, Ordering::SeqCst);
        if params["of"] == "flaky" && call < 2 { Ok(json!({"verdict": "error"})) } else { Ok(json!({"score": 0.9})) }
    });
    let store: Arc<dyn VerdictStore> = Arc::new(MemoryVerdictStore::new());
    let asker = asker(scoring(fake, true).with_verdicts(store), Redactor::new(&[]));
    let (first, _) = settled(&asker, vec![entry(0, "same", Some(0.5))]).await;
    let (again, _) = settled(&asker, vec![entry(0, "same", Some(0.5))]).await;
    assert_eq!(calls.load(Ordering::SeqCst), 1, "the second is read back");
    assert_eq!(first[0].score.as_ref().unwrap().raw["plugin"]["cached"], json!(false));
    assert_eq!(again[0].score.as_ref().unwrap().raw["plugin"]["cached"], json!(true));
    assert_eq!(verdict(&again[0]).0, Verdict::Pass);
    let (failed, _) = settled(&asker, vec![entry(0, "flaky", Some(0.5))]).await;
    let (fixed, _) = settled(&asker, vec![entry(0, "flaky", Some(0.5))]).await;
    assert_eq!((verdict(&failed[0]).0, verdict(&fixed[0]).0), (Verdict::Error, Verdict::Pass));
    assert_eq!(calls.load(Ordering::SeqCst), 3, "the error was asked again");
}

/// A scorer plugin that takes `delay` to answer, counting the calls in flight at once.
struct Slow {
    manifest: PluginManifest,
    delay: Duration,
    flying: AtomicUsize,
    most: Arc<AtomicUsize>,
}

#[async_trait]
impl PluginHost for Slow {
    fn manifest(&self) -> &PluginManifest {
        &self.manifest
    }

    async fn call(&self, _: &str, _: Value, _: Duration) -> Result<Value, PluginError> {
        let now = self.flying.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        self.flying.fetch_sub(1, Ordering::SeqCst);
        Ok(json!({"score": 1}))
    }
}

async fn most_at_once(per_host: usize) -> usize {
    let most = Arc::new(AtomicUsize::new(0));
    let manifest = manifest(decl(None, Duration::from_secs(5)));
    let slow =
        Slow { manifest, delay: Duration::from_millis(40), flying: AtomicUsize::new(0), most: Arc::clone(&most) };
    let asker = Asker::new(Some(scoring(slow, true)), HostLimits::spawn(per_host), Arc::new(Redactor::new(&[])));
    let entries = (0..3).map(|at| entry(at, &format!("call {at}"), Some(0.5))).collect();
    let (results, _) = settled(&asker, entries).await;
    assert!(results.iter().all(|result| result.passed));
    most.load(Ordering::SeqCst)
}

#[tokio::test]
async fn a_calls_plugin_scores_are_asked_at_once_within_the_plugins_per_host_limit() {
    assert_eq!(most_at_once(1).await, 1, "perHost: 1 keeps one call in flight");
    assert_eq!(most_at_once(8).await, 3, "the call's entries go at once");
}

#[path = "drive_security_tests.rs"]
mod security;
