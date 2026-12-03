use vc_interfaces::{ApprovalRequest, Approvals, Decision, Verdict};
use vc_model::{Access, AgentPolicy, CallAccess, Effect};
use vc_testkit::MemoryApprovals;

use super::{AgentCall, Permission, judge};
use crate::sample::agent_engine;

fn sends(profiles: &[&str], effects: &[Effect]) -> AgentCall {
    AgentCall {
        agent: "claude".into(),
        tool: "call_api".into(),
        profiles: profiles.iter().map(|&profile| profile.to_owned()).collect(),
        effects: effects.to_vec(),
        ..AgentCall::default()
    }
}

fn calls(read: Access, change: Access, delete: Access) -> CallAccess {
    CallAccess { read, change, delete }
}

fn policy(run: Access, write: Access, call: CallAccess) -> AgentPolicy {
    AgentPolicy { run, write, call }
}

fn judged(policies: &[(&str, &AgentPolicy)], call: &AgentCall) -> Permission {
    judge(policies, call, "p".into())
}

fn ask(effects: &[Effect], writes: bool) -> Permission {
    Permission::Ask { profile: "p".into(), effects: effects.to_vec(), runs: false, writes, code: Vec::new() }
}

fn refuse(rule: &str) -> Permission {
    Permission::Refuse { rule: rule.into() }
}

#[test]
fn a_read_goes_ahead_under_any_policy() {
    let none = AgentPolicy::default();
    assert_eq!(judged(&[("bare", &none)], &AgentCall::default()), Permission::Allow);
}

#[test]
fn a_run_needs_agents_run() {
    let call = AgentCall { runs: true, ..AgentCall::default() };
    let open = policy(Access::Allow, Access::Deny, CallAccess::default());
    assert_eq!(judged(&[("dev", &open)], &call), Permission::Allow);
    let closed = AgentPolicy::default();
    assert_eq!(judged(&[("dev", &open), ("prod", &closed)], &call), refuse("prod: agents.run is deny"));
}

#[test]
fn a_run_that_asks_waits_for_a_person_and_asks_nothing_else() {
    let call = AgentCall { runs: true, ..AgentCall::default() };
    let asks = policy(Access::Ask, Access::Deny, CallAccess::default());
    let asked =
        Permission::Ask { profile: "p".into(), effects: Vec::new(), runs: true, writes: false, code: Vec::new() };
    assert_eq!(judged(&[("dev", &asks)], &call), asked, "run: ask is a request, never an allow");
}

#[test]
fn each_effect_is_allowed_asked_or_refused() {
    let staging = policy(Access::Allow, Access::Deny, calls(Access::Allow, Access::Deny, Access::Ask));
    let only = |effects: &[Effect]| judged(&[("staging", &staging)], &sends(&[], effects));
    assert_eq!(only(&[Effect::Read]), Permission::Allow);
    assert_eq!(only(&[Effect::Read, Effect::Delete, Effect::Delete]), ask(&[Effect::Delete], false));
    assert_eq!(only(&[Effect::Delete, Effect::Change]), refuse("staging: agents.call.change is deny"));
}

#[test]
fn delete_deny_refuses_a_delete() {
    let no_deletes = policy(Access::Allow, Access::Deny, calls(Access::Allow, Access::Allow, Access::Deny));
    let delete = sends(&[], &[Effect::Delete]);
    assert_eq!(judged(&[("prod", &no_deletes)], &delete), refuse("prod: agents.call.delete is deny"));
    assert_eq!(judged(&[("prod", &no_deletes)], &sends(&[], &[Effect::Change])), Permission::Allow);
}

#[test]
fn an_effect_that_asks_is_asked_as_that_effect() {
    let all_ask = policy(Access::Allow, Access::Deny, calls(Access::Ask, Access::Ask, Access::Ask));
    let both = judged(&[("p", &all_ask)], &sends(&[], &[Effect::Delete, Effect::Read, Effect::Change]));
    assert_eq!(both, ask(&[Effect::Delete, Effect::Read, Effect::Change], false));
}

#[test]
fn an_empty_policy_and_no_profile_deny_every_effect() {
    let none = AgentPolicy::default();
    for effect in Effect::ALL {
        let rule = format!("bare: agents.call.{} is deny", effect.key());
        assert_eq!(judged(&[("bare", &none)], &sends(&[], &[effect])), refuse(&rule));
    }
    let nobody = judged(&[], &sends(&[], &[Effect::Read]));
    assert_eq!(nobody, refuse("no profile: agents.call.read is deny"));
}

#[test]
fn the_most_restrictive_profile_wins_for_each_effect() {
    let dev = policy(Access::Allow, Access::Allow, calls(Access::Allow, Access::Allow, Access::Deny));
    let staging = policy(Access::Allow, Access::Allow, calls(Access::Allow, Access::Ask, Access::Deny));
    let both = [("dev", &dev), ("staging", &staging)];
    assert_eq!(judged(&both, &sends(&[], &[Effect::Read])), Permission::Allow);
    assert_eq!(judged(&both, &sends(&[], &[Effect::Change])), ask(&[Effect::Change], false));
}

#[test]
fn a_write_needs_write() {
    let write = AgentCall { writes: true, ..AgentCall::default() };
    let level = |write| policy(Access::Deny, write, CallAccess::default());
    let (allow, ask_first, deny) = (level(Access::Allow), level(Access::Ask), level(Access::Deny));
    assert_eq!(judged(&[("dev", &allow)], &write), Permission::Allow);
    assert_eq!(judged(&[("dev", &allow), ("staging", &ask_first)], &write), ask(&[], true));
    assert_eq!(judged(&[("staging", &ask_first), ("prod", &deny)], &write), refuse("prod: agents.write is deny"));
}

#[test]
fn the_engine_judges_under_the_active_profiles() {
    let engine = agent_engine(&MemoryApprovals::new());
    let check = |profiles: &[&str], effects: &[Effect]| engine.policy_check(&sends(profiles, effects)).unwrap();
    assert_eq!(check(&[], &[Effect::Delete]), Permission::Allow);
    let staging = Permission::Ask {
        profile: "staging".into(),
        effects: vec![Effect::Delete],
        runs: false,
        writes: false,
        code: Vec::new(),
    };
    assert_eq!(check(&["staging"], &[Effect::Delete]), staging);
    let both = Permission::Ask {
        profile: "dev,prod".into(),
        effects: vec![Effect::Change],
        runs: false,
        writes: false,
        code: Vec::new(),
    };
    assert_eq!(check(&["dev,prod"], &[Effect::Change]), both);
    let bare = refuse("bare: agents.call.read is deny");
    assert_eq!(check(&["bare"], &[Effect::Read]), bare);
    let run = AgentCall { runs: true, profiles: vec!["prod".into()], ..AgentCall::default() };
    assert_eq!(engine.policy_check(&run).unwrap(), refuse("prod: agents.run is deny"));
}

fn always_allow(queue: &MemoryApprovals, effect: Effect) {
    let request = ApprovalRequest {
        agent: "claude".into(),
        tool: "call_api".into(),
        profile: "staging".into(),
        effects: vec![effect],
        summary: "DELETE users#remove".into(),
        arguments: "{}".into(),
    };
    let id = queue.create(&request).unwrap();
    queue.decide(&Decision { id, verdict: Verdict::AlwaysAllow, by: "sam".into() }).unwrap();
}

#[test]
fn an_always_allow_lets_the_effect_through_for_that_profile_and_tool() {
    let queue = MemoryApprovals::new();
    let engine = agent_engine(&queue);
    always_allow(&queue, Effect::Delete);
    assert_eq!(engine.policy_check(&sends(&["staging"], &[Effect::Delete])).unwrap(), Permission::Allow);
    let other_tool = AgentCall { tool: "run_tests".into(), ..sends(&["staging"], &[Effect::Delete]) };
    assert!(matches!(engine.policy_check(&other_tool).unwrap(), Permission::Ask { .. }));
    let change = sends(&["staging"], &[Effect::Delete, Effect::Change]);
    assert!(matches!(engine.policy_check(&change).unwrap(), Permission::Ask { .. }), "a change still asks");
}

#[test]
fn code_always_asks_even_when_the_run_and_every_effect_is_allowed() {
    let open = policy(Access::Allow, Access::Deny, calls(Access::Allow, Access::Deny, Access::Deny));
    let code = vec!["users.seed#seedsUsers: command `echo seeded`".to_owned()];
    let run = AgentCall { runs: true, code: code.clone(), ..sends(&[], &[Effect::Read]) };
    let asked = Permission::Ask { profile: "p".into(), effects: Vec::new(), runs: false, writes: false, code };
    assert_eq!(judged(&[("dev", &open)], &run), asked);
    let closed = AgentPolicy::default();
    assert_eq!(judged(&[("dev", &open), ("prod", &closed)], &run), refuse("prod: agents.run is deny"));
}

#[test]
fn an_always_allow_never_skips_code() {
    let queue = MemoryApprovals::new();
    let engine = agent_engine(&queue);
    always_allow(&queue, Effect::Delete);
    let code = vec!["users#create: function `hooks.ts#seed`".to_owned()];
    let call = AgentCall { code: code.clone(), ..sends(&["staging"], &[Effect::Delete]) };
    let asked =
        Permission::Ask { profile: "staging".into(), effects: vec![Effect::Delete], runs: false, writes: false, code };
    assert_eq!(engine.policy_check(&call).unwrap(), asked);
}

#[test]
fn an_always_allow_on_change_covers_every_change_but_no_delete_and_no_asking_run() {
    let queue = MemoryApprovals::new();
    let engine = agent_engine(&queue);
    always_allow(&queue, Effect::Change);
    let staging = ["staging"];
    let change = engine.policy_check(&sends(&staging, &[Effect::Change])).unwrap();
    assert_eq!(change, Permission::Allow, "a POST, a PUT and a gRPC call all change");
    let delete = engine.policy_check(&sends(&staging, &[Effect::Delete])).unwrap();
    assert!(matches!(delete, Permission::Ask { .. }), "a change rule never covers a delete");
    let both = engine.policy_check(&sends(&staging, &[Effect::Change, Effect::Delete])).unwrap();
    assert_eq!(both, ask_in("staging", &[Effect::Change, Effect::Delete], false), "a delete in the mix still asks");
    let asking_run = ask_in("staging", &[Effect::Change], true);
    assert_eq!(
        engine.standing(asking_run.clone(), "call_api").unwrap(),
        asking_run,
        "a rule never skips a run that asks"
    );
}

fn ask_in(profile: &str, effects: &[Effect], runs: bool) -> Permission {
    Permission::Ask { profile: profile.into(), effects: effects.to_vec(), runs, writes: false, code: Vec::new() }
}
