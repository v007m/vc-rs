use std::fmt::Debug;
use std::time::Duration;

use vc_interfaces::{
    AgentAction, AgentActionLog, AgentActionWriter, ApprovalError, ApprovalId, ApprovalRequest, ApprovalStatus,
    Approvals, Decided, Decision, StandingRule, Verdict,
};
use vc_model::Effect;

/// Builds an empty approval queue.
pub type MakeApprovals<'a> = dyn FnMut() -> Box<dyn Approvals> + Send + 'a;

/// The contract every [`Approvals`] meets (D112, D195). `make` builds an empty queue.
pub async fn approvals_suite(make: &mut MakeApprovals<'_>) {
    queues_requests_newest_first(make().as_ref());
    decides_a_request_once(make().as_ref());
    keeps_always_allow_per_profile_tool_and_effect(make().as_ref());
    waits_for_a_decision_or_expires(make().as_ref()).await;
}

/// The contract every [`AgentActionWriter`] meets (D112, D195).
///
/// # Panics
///
/// When the writer breaks the contract.
pub fn agent_action_writer_suite(writer: &dyn AgentActionWriter) {
    for action in actions() {
        assert_eq!(writer.record(&action), Ok(()));
    }
}

/// The contract every [`AgentActionReader`] meets, over a fresh log it can also write: what
/// was recorded reads back newest first.
///
/// # Panics
///
/// When the reader breaks the contract.
pub fn agent_action_reader_suite(log: &dyn AgentActionLog) {
    assert_eq!(must(log.recent(0)), []);
    let [action, refused] = actions();
    assert_eq!((log.record(&action), log.record(&refused)), (Ok(()), Ok(())));
    let read: Vec<_> = must(log.recent(0)).into_iter().map(|logged| (logged.at_ms, logged.action)).collect();
    assert!(read.len() == 2 && read[0].0 >= read[1].0 && read[1].0 > 0, "{read:?}");
    assert_eq!((&read[0].1, &read[1].1), (&refused, &action), "newest first");
    assert_eq!(must(log.recent(1)).len(), 1);
    let since: Vec<_> = must(log.since(read[0].0)).into_iter().map(|logged| logged.action).collect();
    assert_eq!(since.first(), Some(&refused), "the newest is at or after its own time");
    assert_eq!(must(log.since(read[0].0 + 1)), Vec::new(), "nothing is later than the newest");
}

/// An allowed call, then a refused one.
fn actions() -> [AgentAction; 2] {
    let action = AgentAction {
        agent: "claude".into(),
        tool: "call_api".into(),
        profile: Some("staging".into()),
        arguments: r#"{"api":"users#delete"}"#.into(),
        result: "ok".into(),
        approved_by: Some("sam".into()),
        took_ms: Some(120),
        ran: true,
    };
    let refused = AgentAction {
        profile: None,
        approved_by: None,
        result: "denied".into(),
        took_ms: None,
        ran: false,
        ..action.clone()
    };
    [action, refused]
}

/// What `result` holds, after asserting it is not an error.
fn must<T: Default + Debug>(result: Result<T, ApprovalError>) -> T {
    assert!(result.is_ok(), "{result:?}");
    result.unwrap_or_default()
}

/// A request by `claude` to send `effects` under `profile`, added to `queue`.
fn ask(queue: &dyn Approvals, profile: &str, effects: &[Effect]) -> ApprovalId {
    let created = queue.create(&request(profile, effects));
    assert!(created.is_ok(), "{created:?}");
    created.unwrap_or(ApprovalId::new(0))
}

fn request(profile: &str, effects: &[Effect]) -> ApprovalRequest {
    ApprovalRequest {
        agent: "claude".into(),
        tool: "call_api".into(),
        profile: profile.into(),
        effects: effects.to_vec(),
        summary: "DELETE /users/7".into(),
        arguments: r#"{"api":"users#delete"}"#.into(),
    }
}

fn decision(id: ApprovalId, verdict: Verdict) -> Decision {
    Decision { id, verdict, by: "sam".into() }
}

/// What deciding a request should give: `status`, with a rule `kept` for each of these effects.
fn settled(status: ApprovalStatus, kept: &[Effect]) -> Decided {
    Decided { status, kept: kept.to_vec() }
}

fn rule(profile: &str, tool: &str, effect: Effect) -> StandingRule {
    StandingRule { profile: profile.into(), tool: tool.into(), effect }
}

fn queues_requests_newest_first(queue: &dyn Approvals) {
    assert_eq!(must(queue.list(false)), []);
    let first = ask(queue, "staging", &[Effect::Delete]);
    let second = ask(queue, "prod", &[Effect::Change]);
    assert_ne!(first, second);
    let listed = must(queue.list(true));
    assert_eq!(listed.iter().map(|approval| approval.id).collect::<Vec<_>>(), [second, first]);
    let oldest = listed.last().map(|approval| (&approval.request, approval.status, approval.decided_by.clone()));
    assert_eq!(oldest, Some((&request("staging", &[Effect::Delete]), ApprovalStatus::Pending, None)));
}

fn decides_a_request_once(queue: &dyn Approvals) {
    let approved = ask(queue, "staging", &[Effect::Delete]);
    let denied = ask(queue, "staging", &[Effect::Delete]);
    assert_eq!(queue.decide(&decision(approved, Verdict::Approve)), Ok(settled(ApprovalStatus::Approved, &[])));
    assert_eq!(queue.decide(&decision(denied, Verdict::Deny)), Ok(settled(ApprovalStatus::Denied, &[])));
    assert_eq!(must(queue.list(true)), []);
    let all = must(queue.list(false));
    let statuses: Vec<_> = all.iter().map(|approval| (approval.status, approval.decided_by.as_deref())).collect();
    assert_eq!(statuses, [(ApprovalStatus::Denied, Some("sam")), (ApprovalStatus::Approved, Some("sam"))]);
    assert_eq!(queue.decide(&decision(approved, Verdict::Deny)), Err(ApprovalError::Decided { id: approved }));
    let unknown = ApprovalId::new(999);
    assert_eq!(queue.decide(&decision(unknown, Verdict::Approve)), Err(ApprovalError::Unknown { id: unknown }));
    let found = must(queue.get(approved)).map(|approval| (approval.id, approval.status, approval.decided_by));
    assert_eq!(found, Some((approved, ApprovalStatus::Approved, Some("sam".into()))));
    assert_eq!(queue.get(unknown), Ok(None));
    assert_eq!(queue.always_allowed(&rule("staging", "call_api", Effect::Delete)), Ok(false), "once adds no rule");
}

fn keeps_always_allow_per_profile_tool_and_effect(queue: &dyn Approvals) {
    assert_eq!(queue.always_allowed(&rule("staging", "call_api", Effect::Change)), Ok(false));
    let id = ask(queue, "staging", &[Effect::Change, Effect::Delete]);
    let kept = Ok(settled(ApprovalStatus::Approved, &[Effect::Change, Effect::Delete]));
    assert_eq!(queue.decide(&decision(id, Verdict::AlwaysAllow)), kept, "the result names the rules kept");
    assert_eq!(queue.always_allowed(&rule("staging", "call_api", Effect::Change)), Ok(true));
    assert_eq!(queue.always_allowed(&rule("staging", "call_api", Effect::Delete)), Ok(true));
    assert_eq!(queue.always_allowed(&rule("staging", "call_api", Effect::Read)), Ok(false));
    assert_eq!(queue.always_allowed(&rule("prod", "call_api", Effect::Change)), Ok(false));
    assert_eq!(queue.always_allowed(&rule("staging", "run_tests", Effect::Change)), Ok(false));
    let code = ask(queue, "staging", &[]);
    let nothing = Ok(settled(ApprovalStatus::Approved, &[]));
    assert_eq!(queue.decide(&decision(code, Verdict::AlwaysAllow)), nothing, "no effect, no rule (D202)");
}

async fn waits_for_a_decision_or_expires(queue: &dyn Approvals) {
    let decided = ask(queue, "staging", &[Effect::Delete]);
    assert_eq!(queue.decide(&decision(decided, Verdict::Deny)), Ok(settled(ApprovalStatus::Denied, &[])));
    assert_eq!(queue.wait(decided, Duration::from_secs(5)).await, Ok(ApprovalStatus::Denied));
    let waiting = ask(queue, "staging", &[Effect::Delete]);
    assert_eq!(queue.wait(waiting, Duration::from_millis(50)).await, Ok(ApprovalStatus::Expired));
    assert!(must(queue.list(true)).is_empty(), "an expired request is no longer pending");
    assert_eq!(queue.decide(&decision(waiting, Verdict::Approve)), Err(ApprovalError::Decided { id: waiting }));
    let unknown = ApprovalId::new(999);
    assert_eq!(queue.wait(unknown, Duration::from_millis(50)).await, Err(ApprovalError::Unknown { id: unknown }));
}
