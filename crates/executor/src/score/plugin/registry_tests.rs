use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use vc_interfaces::{PluginKind, PluginManifest, PluginPermissions, PluginScorer, Secrets};
use vc_model::PluginScorerOf;
use vc_testkit::FakePlugin;

use super::{PluginScorers, ScorerPlugin};

fn scorer(name: &str) -> ScorerPlugin {
    let decl = PluginScorer {
        name: name.to_owned(),
        of: PluginScorerOf::Text,
        threshold: None,
        timeout: Duration::from_secs(1),
        cache: true,
        schema: json!({}),
    };
    let manifest = PluginManifest {
        id: "guard".to_owned(),
        version: "1.0.0".to_owned(),
        kind: PluginKind::Scorer,
        command: "guard".to_owned(),
        args: Vec::new(),
        permissions: PluginPermissions::default(),
        types: Vec::new(),
        scorers: vec![decl.clone()],
        formats: Vec::new(),
    };
    ScorerPlugin::new(Arc::new(FakePlugin::new(manifest, &Secrets::new())), decl, "blake3-a".to_owned())
}

#[test]
fn a_scorer_is_found_by_name_and_redacted_unless_granted_otherwise() {
    let scorers = PluginScorers::new().with(scorer("llamaGuard")).with(scorer("lynx").redacted(false));
    let guard = scorers.get(("llamaGuard", "guard")).unwrap();
    assert_eq!((guard.decl().name.as_str(), guard.integrity(), guard.is_redacted()), ("llamaGuard", "blake3-a", true));
    assert!(!scorers.get(("lynx", "guard")).unwrap().is_redacted());
    assert!(!scorers.is_empty() && PluginScorers::new().is_empty());
    let debug = format!("{scorers:?}");
    assert!(debug.contains("guard") && debug.contains("llamaGuard"), "{debug}");
}

#[test]
fn an_unusable_or_missing_scorer_says_why_with_v5118() {
    let scorers = PluginScorers::new().unusable("llamaGuard", ("guard", "not listed in `plugins:`"));
    assert_eq!(
        scorers.get(("llamaGuard", "guard")).unwrap_err(),
        "V5118: plugin `guard` could not start: not listed in `plugins:`"
    );
    assert_eq!(
        scorers.get(("lynx", "guard")).unwrap_err(),
        "V5118: plugin `guard` could not start: the run has no plugin `guard` adding the scorer `lynx`"
    );
    let usable = scorers.with(scorer("llamaGuard"));
    assert!(usable.get(("llamaGuard", "guard")).is_ok(), "a usable scorer replaces the reason");
    let elsewhere = usable.get(("llamaGuard", "other")).unwrap_err();
    assert!(elsewhere.contains("the run has no plugin `other`"), "a scorer is asked of the plugin its entry names");
}
