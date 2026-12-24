use std::time::Duration;

use serde_json::{Number, json};
use vc_interfaces::PluginPermissions;
use vc_model::PluginScorerOf;

use super::clash;
use crate::plugin_lock::Locked;
use crate::plugin_manifest::manifest;

/// A scorer plugin's manifest with `scorers` as written.
fn scorer(scorers: &str) -> String {
    format!("id: toxicity\nversion: 0.1.0\ntype: scorer\nentry: {{command: python3, args: [toxicity.py]}}\n{scorers}")
}

const TOXICITY: &str = concat!(
    "scorers:\n",
    "  - name: toxicity\n",
    "    of: text\n",
    "    threshold: 0.7\n",
    "    timeout: 5s\n",
    "    cache: false\n",
    "    schema:\n",
    "      type: object\n",
    "      additionalProperties: false\n",
    "      properties:\n",
    "        attributes: {type: array, items: {enum: [toxicity, insult]}}\n",
    "  - name: caption\n",
    "    of: image\n",
    "    schema: {type: object}\n",
);

/// The refusal for a manifest of `toxicity` whose one scorer is `item`.
fn one(item: &str) -> String {
    manifest(&scorer(&format!("scorers:\n  - {item}\n"))).unwrap_err()
}

#[test]
fn a_scorer_plugin_lists_its_scorers_with_their_kind_threshold_timeout_cache_and_schema() {
    let read = manifest(&scorer(TOXICITY)).unwrap();
    let [toxicity, caption] = read.scorers.as_slice() else { panic!("{:?}", read.scorers) };
    assert_eq!(toxicity.name, "toxicity", "a scorer may share its plugin's ID (D1396)");
    assert_eq!((toxicity.of, toxicity.timeout, toxicity.cache), (PluginScorerOf::Text, Duration::from_secs(5), false));
    assert_eq!(toxicity.threshold, Number::from_f64(0.7));
    assert!((toxicity.default_threshold() - 0.7).abs() < f64::EPSILON);
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {"attributes": {"type": "array", "items": {"enum": ["toxicity", "insult"]}}},
    });
    assert_eq!(toxicity.schema, schema);
    assert_eq!((caption.of, caption.timeout, caption.cache), (PluginScorerOf::Image, Duration::from_secs(30), true));
    assert_eq!(caption.threshold, None);
    assert!((caption.default_threshold() - 0.5).abs() < f64::EPSILON, "the default threshold");
    assert_eq!(read.types, []);
}

#[test]
fn a_scorer_plugin_lists_at_least_one_scorer_and_no_other_kind_lists_any() {
    assert_eq!(manifest(&scorer("")).unwrap_err(), "a scorer plugin lists no `scorers`");
    assert_eq!(manifest(&scorer("scorers: []\n")).unwrap_err(), "a scorer plugin lists no `scorers`");
    let executor = scorer(TOXICITY).replace("type: scorer", "type: executor");
    let refused = manifest(&executor).unwrap_err();
    assert_eq!(refused, "it is an executor plugin and lists `scorers`; only a scorer plugin adds scorers");
    let reporter = scorer(TOXICITY).replace("type: scorer", "type: reporter");
    assert!(manifest(&reporter).unwrap_err().starts_with("it is a reporter plugin and lists `scorers`"));
    let types = format!("{TOXICITY}types: [{{name: kv, schema: {{}}}}]\n");
    let refused = manifest(&scorer(&types)).unwrap_err();
    assert_eq!(refused, "it is a scorer plugin and lists `types`; only an executor plugin adds api types");
    assert_eq!(manifest(&scorer("scorers: toxicity\n")).unwrap_err(), "`scorers` is a value, not a list");
}

#[test]
fn a_scorer_name_is_a_camel_case_word_no_built_in_scorer_and_not_plugin() {
    let named = |name: &str| one(&format!("{{name: {name}, schema: {{}}}}"));
    assert_eq!(named("tox-city"), "its scorer `tox-city` is not a camelCase word, such as `toxCity`");
    assert_eq!(named("Toxicity"), "its scorer `Toxicity` is not a camelCase word, such as `toxicity`");
    for built_in in ["match", "judge", "toolCalls", "embedding"] {
        assert_eq!(named(built_in), format!("its scorer `{built_in}` is a built-in scorer"));
    }
    assert_eq!(named("plugin"), "its scorer `plugin` is a name vc keeps for plugin scores");
}

#[test]
fn a_scorer_listed_twice_or_without_a_name_or_schema_is_refused() {
    let twice = scorer("scorers:\n  - {name: tox, schema: {}}\n  - {name: tox, schema: {type: object}}\n");
    assert_eq!(manifest(&twice).unwrap_err(), "it lists the scorer `tox` twice");
    assert_eq!(one("{schema: {}}"), "a `scorers` item has no `name`");
    assert_eq!(one("{name: tox}"), "its scorer `tox` has no `schema`");
    let bad = one("{name: tox, schema: {type: object, properties: {a: {type: strung}}}}");
    assert!(bad.starts_with("the schema of its scorer `tox` does not compile: "), "{bad}");
    assert!(bad.ends_with("(at `/properties/a/type`)"), "{bad}");
}

#[test]
fn a_scorer_s_of_threshold_timeout_and_cache_are_held_to_their_ranges() {
    let with = |key: &str| one(&format!("{{name: tox, {key}, schema: {{}}}}"));
    assert_eq!(
        with("of: video"),
        "its scorer `tox` has `of: video`, not one of `text`, `toolCalls`, `value`, `image`, `audio`"
    );
    assert_eq!(with("threshold: 2"), "its scorer `tox` has `threshold: 2`, not a number from 0 to 1");
    assert_eq!(with("threshold: -0.1"), "its scorer `tox` has `threshold: -0.1`, not a number from 0 to 1");
    assert_eq!(with("threshold: high"), "its scorer `tox` has `threshold: high`, not a number from 0 to 1");
    assert_eq!(with("timeout: 500ms"), "its scorer `tox` has `timeout: 500ms`, not a duration from 1s to 5m");
    assert_eq!(with("timeout: 6m"), "its scorer `tox` has `timeout: 6m`, not a duration from 1s to 5m");
    assert_eq!(with("timeout: soon"), "its scorer `tox` has `timeout: soon`, not a duration from 1s to 5m");
    assert_eq!(with("cache: maybe"), "its scorer `tox` has `cache: maybe`, not true or false");
    let edges = scorer(
        "scorers:\n  - {name: tox, threshold: 0, timeout: 1s, schema: {}}\n  - {name: two, threshold: 1, timeout: 5m, schema: {}}\n",
    );
    assert_eq!(manifest(&edges).unwrap().scorers[1].timeout, Duration::from_secs(300));
}

#[test]
fn only_a_scorer_plugin_may_set_redacted_false_and_any_plugin_may_set_true() {
    let unredacted = format!("{}permissions: {{redacted: false}}\n", scorer(TOXICITY));
    assert!(!manifest(&unredacted).unwrap().permissions.redacted);
    assert!(manifest(&scorer(TOXICITY)).unwrap().permissions.redacted, "redacted unless it says otherwise (D1401)");
    let reporter = "id: report\nversion: 1\ntype: reporter\nentry: {command: x}\n";
    let refused = manifest(&format!("{reporter}permissions: {{redacted: false}}\n")).unwrap_err();
    assert_eq!(
        refused,
        "it is a reporter plugin and sets `permissions.redacted: false`; only a scorer or format plugin's inputs skip redact.rules"
    );
    assert!(manifest(&format!("{reporter}permissions: {{redacted: true}}\n")).unwrap().permissions.redacted);
    let wrong = manifest(&format!("{reporter}permissions: {{redacted: [no]}}\n")).unwrap_err();
    assert_eq!(wrong, "`redacted` is a list, not true or false");
}

fn locked(id: &str, scorers: &[&str]) -> Locked {
    Locked {
        id: id.to_owned(),
        source: format!("path:plugins/{id}"),
        resolved: format!("plugins/{id}"),
        integrity: "blake3-abc".to_owned(),
        types: Vec::new(),
        formats: Vec::new(),
        scorers: scorers.iter().map(|name| (*name).to_owned()).collect(),
        permissions: PluginPermissions::default(),
    }
}

#[test]
fn a_scorer_another_plugin_adds_is_refused_but_the_plugin_s_own_again_is_not() {
    let toxicity = manifest(&scorer(TOXICITY)).unwrap();
    let refused = clash("toxicity", &toxicity.scorers, &[locked("guard", &["llamaGuard", "caption"])]).unwrap_err();
    assert_eq!(
        refused,
        "its scorer `caption` is added by the plugin `guard` already: rename the scorer, or `vc plugin remove guard` first"
    );
    let again = [locked("toxicity", &["toxicity", "caption"])];
    assert_eq!(clash("toxicity", &toxicity.scorers, &again), Ok(()), "adding it again updates it");
    assert_eq!(clash("toxicity", &toxicity.scorers, &[locked("guard", &["llamaGuard"])]), Ok(()));
}
