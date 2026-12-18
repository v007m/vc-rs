use indexmap::IndexMap;
use serde_json::{Number, Value, json};
use vc_model::{Stopped, TranscriptTurn};

use super::{Log, looped_ai, summed_cost, summed_usage, unrun};
use crate::machine::Called;

fn turn(usage: Value) -> TranscriptTurn {
    TranscriptTurn {
        exchange: 0,
        text: String::new(),
        finish_reason: None,
        model: None,
        elapsed_ms: 1,
        first_token_ms: None,
        usage,
        cost: None,
        tools: Vec::new(),
        user: None,
    }
}

#[test]
fn usage_is_summed_per_count_and_null_where_no_turn_sent_it() {
    let turns = [turn(json!({"inputTokens": 10, "outputTokens": null})), turn(json!({"inputTokens": 5}))];
    let usage = summed_usage(&turns.iter().map(|turn| &turn.usage).collect::<Vec<_>>());
    assert_eq!((&usage["inputTokens"], &usage["outputTokens"]), (&json!(15), &Value::Null));
}

#[test]
fn cost_is_the_sum_or_null_when_any_turn_could_not_be_priced() {
    assert_eq!(summed_cost(&[Some(1_500_000), Some(500_000)]), Number::from_f64(0.000_002));
    assert_eq!(summed_cost(&[Some(1_500_000), None]), None, "an incomplete sum is not a total");
    assert_eq!(summed_cost(&[]), Number::from_f64(0.0));
}

#[test]
fn the_looped_ai_keeps_the_last_answer_and_adds_the_totals_history_and_transcript() {
    let mut log = Log::default();
    log.turns.push(turn(json!({"inputTokens": 3})));
    log.costs.push(None);
    let transcript = log.transcript(Stopped::Answered);
    let last = json!({"text": "hi", "model": "m", "cost": 0.5, "contexts": []});
    let ai = looped_ai(&last, (&[json!("a"), json!("b")], &transcript), json!(["history"]));
    assert_eq!((&ai["text"], &ai["model"], &ai["cost"]), (&json!("hi"), &json!("m"), &Value::Null));
    assert_eq!((&ai["contexts"], &ai["messages"]), (&json!(["a", "b"]), &json!(["history"])));
    assert_eq!((&ai["loop"]["stopped"], &ai["usage"]["inputTokens"]), (&json!("answered"), &json!(3)));
}

#[test]
fn closing_marks_the_last_turn_s_calls_as_not_run_unless_they_got_results() {
    let mut log = Log::default();
    let mut asked = turn(Value::Null);
    asked.tools = vec![unrun(&Called::new("c1", "lookup", json!({})), &IndexMap::new())];
    log.turns.push(asked);
    log.close(Stopped::Until);
    let tool = &log.turns[0].tools[0];
    assert_eq!((tool.kind, tool.error.as_deref()), (None, Some("not run: the conversation stopped (until)")));
    log.answered = true;
    log.turns[0].tools[0].error = None;
    log.close(Stopped::Max);
    assert_eq!(log.turns[0].tools[0].error, None);
}
