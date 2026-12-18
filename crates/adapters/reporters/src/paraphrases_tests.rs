use std::sync::Arc;

use serde_json::json;
use vc_model::{ActionId, ActionOutcome, AskedNote, Event, Failure, OwnerKey};

use super::{ParaphraseTally, asked_json};
use crate::collect::Collector;
use crate::testing::{self, Ticks};

fn note(cached: bool, cost: Option<u64>) -> AskedNote {
    AskedNote {
        pipe: "paraphrase".to_owned(),
        api: "rewriters#mini".to_owned(),
        model: Some("rewriter-model".to_owned()),
        variant: 2,
        cached,
        cost,
        rewrites_hash: "0123456789ab".to_owned(),
    }
}

/// The sample run, then a call with `asked` on its exchange and a lifecycle call that failed for
/// want of a rewrite.
fn collected(asked: Vec<AskedNote>) -> Collector {
    let (program, plan) = testing::project();
    let mut collector = Collector::new(Arc::new(Ticks::default()));
    for event in testing::script(&program, &plan) {
        collector.take(&event);
    }
    let (action, owner) = (ActionId::new(0), OwnerKey::Run);
    let exchange = Box::new(testing::exchange("{}", "{}"));
    collector.take(&Event::Exchanged { action, owner, exchange, asked });
    let failure = Failure::new("paraphrase: the rewriter gave 2 of 5 rewrites").with_code("V5159".to_owned());
    collector.take(&Event::ActionFinished { action, owner, outcome: ActionOutcome::Failed(failure) });
    collector
}

#[test]
fn a_run_sums_its_rewriter_calls_and_cost_and_counts_cached_and_failed() {
    let tally = ParaphraseTally::of_collected(&collected(vec![
        note(false, Some(1_500_000_000)),
        note(false, None),
        note(true, None),
        note(false, Some(1_600_000_000)),
    ]));
    assert_eq!(tally, ParaphraseTally { calls: 3, cached: 1, cost: Some(0.0031), failed: 1 });
    assert_eq!(tally.line().as_deref(), Some("paraphrases: 3 calls · 1 cached · $0.0031 · 1 failed"));
    assert_eq!(tally.to_json(), Some(json!({"calls": 3, "cached": 1, "cost": 0.0031, "failed": 1})));
}

#[test]
fn a_run_with_no_paraphrase_says_nothing() {
    let (program, plan) = testing::project();
    let mut collector = Collector::new(Arc::new(Ticks::default()));
    for event in testing::script(&program, &plan) {
        collector.take(&event);
    }
    let tally = ParaphraseTally::of_collected(&collector);
    assert_eq!((tally.line(), tally.to_json()), (None, None));
}

#[test]
fn a_note_reads_with_its_cost_in_usd() {
    let shown = asked_json(&[note(false, Some(15_000_000)), note(true, None)]);
    assert_eq!(
        shown[0],
        json!({"pipe": "paraphrase", "api": "rewriters#mini", "model": "rewriter-model", "variant": 2,
               "cached": false, "cost": 1.5e-5, "rewritesHash": "0123456789ab"})
    );
    assert_eq!(shown[1]["cost"], json!(null));
}
