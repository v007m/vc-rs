use vc_model::{ActionId, AskedNote, Event, OwnerKey};

use super::Tallies;
use crate::testing;

fn note(cached: bool) -> AskedNote {
    AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: None,
        variant: 1,
        cached,
        cost: None,
        rewrites_hash: "0123456789ab".to_owned(),
    }
}

/// The sample run's events, then a call whose exchange asked for two rewrites, one cached.
fn told() -> Tallies {
    let (program, plan) = testing::project();
    let mut tallies = Tallies::default();
    for event in testing::script(&program, &plan) {
        tallies.take(&event);
    }
    let exchange = Box::new(testing::exchange("{}", "{}"));
    let asked = vec![note(false), note(true)];
    tallies.take(&Event::Exchanged { action: ActionId::new(0), owner: OwnerKey::Run, exchange, asked });
    tallies
}

#[test]
fn a_run_without_model_or_plugin_scores_or_rewrites_has_no_totals_lines() {
    let (program, plan) = testing::project();
    let mut tallies = Tallies::default();
    for event in testing::script(&program, &plan) {
        tallies.take(&event);
    }
    assert_eq!(tallies.lines(), Vec::<String>::new());
}

#[test]
fn the_lines_are_worded_as_the_console_words_them() {
    assert_eq!(told().lines(), ["paraphrases: 1 call · 1 cached"]);
}
