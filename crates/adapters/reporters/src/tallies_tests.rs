use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use vc_model::{
    ActionId, ActionOutcome, AskedNote, Event, Failure, InstanceId, OwnerKey, TestId, TestResult, TestStatus, Verdict,
};

use super::{Tallies, lines};
use crate::collect::Collector;
use crate::context::SystemStopwatch;
use crate::judges::tests::score_of;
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

fn scored(test: TestId, (action, owner): (u32, OwnerKey), (scorer, verdict, raw): (&str, Verdict, Value)) -> Event {
    let mut check = testing::sample_check(test);
    check.score = Some(score_of(scorer, verdict, raw));
    Event::CheckEvaluated { action: ActionId::new(action), owner, check: Box::new(check) }
}

fn judged(calls: u64, cost: f64, cached: bool) -> (&'static str, Verdict, Value) {
    ("judge", Verdict::Pass, json!({"judge": {"calls": calls, "cost": cost, "cached": cached}}))
}

fn toxicity(verdict: Verdict, cost: Option<f64>) -> (&'static str, Verdict, Value) {
    ("toxicity", verdict, json!({"plugin": {"id": "toxicity", "cost": cost, "cached": false}}))
}

fn ended(action: u32, owner: OwnerKey, unmade: bool) -> Event {
    let failure = Failure::new("paraphrase: the rewriter gave 2 of 5 rewrites").with_code("V5159");
    let outcome = if unmade { ActionOutcome::Failed(failure) } else { ActionOutcome::Passed };
    Event::ActionFinished { action: ActionId::new(action), owner, outcome }
}

fn finished(test: TestId, instance: u32) -> Event {
    let instance = Some(InstanceId::new(instance));
    let result = TestResult {
        test,
        instance,
        status: TestStatus::Passed,
        attempts: 1,
        failure: None,
        reason: None,
        duration: Duration::ZERO,
    };
    Event::TestFinished { result }
}

/// Judge, plugin and built-in scores in tests and a lifecycle action, rewrites asked and failed
/// for, and the scores of an action and an instance that never finished, which count for none.
fn scored_run() -> Vec<Event> {
    let (program, _) = testing::project();
    let test = *program.tests.keys().next().unwrap();
    let [first, second, third] = [0, 1, 2].map(|instance| OwnerKey::Instance(InstanceId::new(instance)));
    let score = |action, owner, scored_as| scored(test, (action, owner), scored_as);
    let exchange = Box::new(testing::exchange("{}", "{}"));
    let asked = vec![note(false), note(true)];
    vec![
        score(0, first, judged(3, 0.1, false)),
        score(0, first, toxicity(Verdict::Pass, Some(0.001))),
        score(0, first, ("match", Verdict::Pass, json!({"matched": true}))),
        ended(0, first, false),
        score(1, OwnerKey::Run, judged(1, 0.2, false)),
        ended(1, OwnerKey::Run, true),
        score(2, second, judged(5, 9.0, true)),
        score(2, second, toxicity(Verdict::Unknown, None)),
        ended(2, second, true),
        score(3, third, judged(2, 1.0, false)),
        ended(3, third, false),
        score(4, first, judged(7, 3.0, false)),
        finished(test, 1),
        finished(test, 0),
        Event::Exchanged { action: ActionId::new(5), owner: OwnerKey::Run, exchange, asked },
    ]
}

#[test]
fn the_counted_lines_are_the_collected_ones_for_a_run_with_judge_plugin_and_paraphrase_results() {
    let (mut tallies, mut collector) = (Tallies::default(), Collector::new(Arc::new(SystemStopwatch::start())));
    for event in scored_run() {
        tallies.take(&event);
        collector.take(&event);
    }
    let counted = tallies.lines();
    assert_eq!(
        counted,
        [
            "judges: 4 calls · 1 cached · $0.3000",
            "plugin scores: 2 · 0 cached · $0.0010 · 1 unknown",
            "paraphrases: 1 call · 1 cached · 2 failed",
        ]
    );
    assert_eq!(counted, lines(&collector), "byte for byte the console's");
}
