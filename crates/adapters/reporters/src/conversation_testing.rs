//! A conversation for the reporters' tests: a looped call in the passed and the failed test of
//! the scripted run (`testing::script`).

use serde_json::{Value, json};
use vc_model::{Event, OwnerKey, Stopped, Transcript};

/// A turn's numbers: 812 ms, 210 tokens in and 18 out, $0.0004.
fn turn(exchange: u32, text: &str, tools: &Value) -> Value {
    let reason = if tools.as_array().is_some_and(Vec::is_empty) { "stop" } else { "tool_calls" };
    json!({
        "exchange": exchange, "text": text, "finishReason": reason, "model": "gpt-4.1-mini",
        "elapsedMs": 812, "firstTokenMs": null, "usage": {"inputTokens": 210, "outputTokens": 18},
        "cost": 0.0004, "tools": tools, "user": null,
    })
}

/// Two turns: `lookupOrder` and an unknown `sendEmail`, then the answer; stopped as `stopped`.
pub fn transcript(stopped: Stopped) -> Transcript {
    let args = json!({"orderId": "4411"});
    let tools = json!([
        {"id": "call_1", "name": "lookupOrder", "args": args, "result": {"orderId": "4411", "status": "processing"},
         "error": null, "kind": "result", "exchange": null},
        {"id": "call_2", "name": "sendEmail", "args": args, "result": {"error": "unknown tool sendEmail"},
         "error": "unknown tool sendEmail", "kind": null, "exchange": null},
    ]);
    let whole = json!({
        "stopped": stopped.key(), "elapsedMs": 2100, "opening": "Where is order 4411?",
        "turns": [turn(0, "", &tools), turn(1, "Your order 4411 is processing.", &json!([]))],
        "usage": {"inputTokens": 420, "outputTokens": 36}, "cost": 0.0008, "user": null,
    });
    serde_json::from_value(whole).unwrap_or_else(|error| panic!("the test transcript reads: {error}"))
}

/// `events` with a conversation before the action of instance 0 (passed) and of instance 1
/// (failed, stopped at `max`) ends.
pub fn conversed(events: Vec<Event>) -> Vec<Event> {
    let mut out = Vec::new();
    for event in events {
        if let Event::ActionFinished { action, owner: owner @ OwnerKey::Instance(instance), .. } = &event
            && instance.index() < 2
        {
            let stopped = if instance.index() == 0 { Stopped::Answered } else { Stopped::Max };
            let transcript = Box::new(transcript(stopped));
            out.push(Event::Conversed { action: *action, owner: *owner, transcript });
        }
        out.push(event);
    }
    out
}

/// The snapshot of the scripted run with the two conversations: the passed test's kept without
/// its texts, the failed test's with them, as `history.bodies: failed` keeps bodies.
pub fn snapshot() -> crate::RunSnapshot {
    let (capture, _captured) = crate::testing::Capture::new();
    let context = crate::testing::context(capture);
    let events = conversed(crate::testing::script(&context.program(), context.plan()));
    crate::testing::record(&context, &events).1
}
