//! Which apis a `call:` tool may not call (D1375). A tool's call goes through the agent policy
//! (D849) as an agent's does: an api that reads is sent under any profile; one that changes or deletes is sent only
//! when every active profile's `agents.call` allows that effect, and with no active profile the
//! default denies. A run cannot stop for a person, so `ask` refuses as `deny` does. Each api is
//! judged once per run; the executor gets the refused ones with the rule and never sends them.

use std::collections::BTreeMap;

use vc_model::{ActionId, ActionKind, Api, ApiId, Effect, Program, ToolSource};

use crate::policy::{AgentCall, Permission, Scope, judged_in};

/// Each api a `call:` tool of the program calls that the `active` profiles refuse, with the rule.
pub fn refused_tools(active: &Scope<'_>) -> BTreeMap<ApiId, String> {
    let program = active.program;
    let loops = program.actions.iter().filter_map(|action| action.agent_loop.as_deref());
    let mut refused = BTreeMap::new();
    for (name, tool) in loops.flat_map(|spec| spec.tools.iter()) {
        let ToolSource::Call(call) = &tool.source else { continue };
        let Some(api) = called(program, call.action).filter(|api| !refused.contains_key(&api.id)) else { continue };
        if let Some(rule) = refusal(active, (name, api)) {
            refused.insert(api.id, rule);
        }
    }
    refused
}

/// The api the action `id` calls.
fn called(program: &Program, id: ActionId) -> Option<&Api> {
    let action = program.actions.get(usize::try_from(id.index()).ok()?)?;
    let ActionKind::Call(api) = &action.kind else { return None };
    program.apis.get(api)
}

/// Why the tool `name` may not call `api`; `None` when it may. Reads always go: only the
/// changes and deletes are judged.
fn refusal(active: &Scope<'_>, (name, api): (&str, &Api)) -> Option<String> {
    let writes: Vec<_> = vc_compiler::effects(api).into_iter().filter(|effect| *effect != Effect::Read).collect();
    if writes.is_empty() {
        return None;
    }
    let call = AgentCall { tool: name.to_owned(), effects: writes, ..AgentCall::default() };
    match judged_in(active, &call) {
        Permission::Allow => None,
        Permission::Refuse { rule } => Some(rule),
        Permission::Ask { profile, effects, .. } => Some(asked(&profile, &effects)),
    }
}

/// The rule of a call that would ask: a run cannot.
fn asked(profile: &str, effects: &[Effect]) -> String {
    let keys: Vec<_> = effects.iter().map(|effect| format!("agents.call.{}", effect.key())).collect();
    format!("{profile}: {} is ask, and a run cannot ask", keys.join(", "))
}

#[cfg(test)]
#[path = "tool_policy_tests.rs"]
mod tests;
