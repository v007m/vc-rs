//! The agent policy (D195): whether an agent's tool call may go ahead, is refused, or waits
//! for a person's approval.
//!
//! Each field of a call is judged on its own under every active profile, and the most
//! restrictive answer wins: `run` for a call that runs tests, each effect its requests have
//! (read, change, delete) against `call`, and `write` for a call that writes (D849). A profile
//! without an `agents` block allows reads only. A person's "always allow" for the profiles, tool
//! and effect turns an effect that asks into one that is allowed. A call that would run a
//! `command:` or `function:` action always asks, and no always-allow skips that (D202).
//!
//! The approval flow still keys its requests and always-allow rules by method: an effect that asks
//! is asked as its representative method (`GET`, `POST`, `DELETE`), so a rule covers every request
//! of that effect. Moving the store to effects is the approvals' own change.

use std::sync::Arc;

use serde_json::Value;
use vc_interfaces::{ConfigEntry, StandingRule};
use vc_model::{Access, AgentPolicy, Effect, Method, ProfileId, Program};

use crate::approvals::store_error;
use crate::plan::{self, profile_flag};
use crate::{Engine, EngineError};

/// The label the policy uses when the project has no profile.
const NO_PROFILE: &str = "no profile";

/// One tool call an agent wants to make, as the policy sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::exhaustive_structs,
    reason = "built by the apps with `..Default::default()`; every user is in this repo (D160)"
)]
pub struct AgentCall {
    /// The agent's name, from the MCP client.
    pub agent: String,
    /// The tool: `run_tests`, `call_api`, `write_definition`.
    pub tool: String,
    /// `--profile` as the agent gave it, in order; the default profiles when empty.
    pub profiles: Vec<String>,
    /// What the requests the call would send do to the service (D849).
    pub effects: Vec<Effect>,
    /// Whether the call runs tests (`agents.run`).
    pub runs: bool,
    /// Whether the call writes definition files (`agents.write`).
    pub writes: bool,
    /// The `command:` and `function:` actions the call would run, each with where it sits and
    /// what it runs; any of them makes the call ask (D202).
    pub code: Vec<String>,
    /// One line for a person: what would run, be sent or be written.
    pub summary: String,
    /// The call's arguments, as the agent sent them; redacted before they are stored.
    pub arguments: Value,
    /// When it went ahead, in milliseconds since the Unix epoch: set by the gate, or by the app
    /// for a reading tool, which has none. The log counts how long it took from here (D710).
    pub started_ms: Option<u64>,
}

/// What the policy says about an [`AgentCall`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::exhaustive_enums, reason = "closed set of policy answers, matched by the apps (D160)")]
pub enum Permission {
    /// The call goes ahead.
    Allow,
    /// The call is refused; nothing is sent or written.
    Refuse {
        /// The profile's `agents` rule that refuses it, such as `prod: agents.run is deny`.
        rule: String,
    },
    /// The call waits for a person to approve it (`vc approve <id>`).
    Ask {
        /// The active profiles, comma-joined: what an approval and an always-allow are for.
        profile: String,
        /// The methods that need approval: one for each effect that asks, as `representative`.
        methods: Vec<Method>,
        /// Whether the run needs approval (`run: ask`); no always-allow skips it.
        runs: bool,
        /// Whether the write needs approval (`write: ask`).
        writes: bool,
        /// The code the call would run, which always needs approval (D202).
        code: Vec<String>,
    },
}

/// The active profiles of a call: their IDs in the program, and their names.
pub struct Scope<'a> {
    pub program: &'a Program,
    pub ids: &'a [ProfileId],
    pub names: &'a [String],
}

impl Engine {
    /// What the `agents` blocks of the active profiles say about `call`; the most restrictive
    /// rule wins for each field, and a person's always-allow rules apply (D195).
    ///
    /// # Errors
    ///
    /// The errors of loading the project and choosing its profiles, and
    /// [`EngineError::History`] when the always-allow rules cannot be read.
    pub fn policy_check(&self, call: &AgentCall) -> Result<Permission, EngineError> {
        self.judged(call).map(|(permission, _)| permission)
    }

    /// [`Engine::policy_check`], with the program it judged under: its config says what to
    /// redact from the call's arguments.
    pub(crate) fn judged(&self, call: &AgentCall) -> Result<(Permission, Arc<Program>), EngineError> {
        let flags: Vec<ConfigEntry> = profile_flag(&call.profiles).into_iter().collect();
        let layered = self.layered(&[], &flags)?;
        let (ids, names) = plan::profiles(&layered.program, layered.settings.profiles.as_ref())?;
        let permission = self.permission(&Scope { program: &layered.program, ids: &ids, names: &names }, call)?;
        Ok((permission, layered.program))
    }

    /// The policy's answer for `call` under `active`, with the always-allow rules applied.
    pub(crate) fn permission(&self, active: &Scope<'_>, call: &AgentCall) -> Result<Permission, EngineError> {
        let found = active.ids.iter().zip(active.names);
        let mut policies: Vec<(&str, &AgentPolicy)> = found
            .filter_map(|(id, name)| active.program.profiles.get(id).map(|profile| (name.as_str(), &profile.agents)))
            .collect();
        let none = AgentPolicy::default();
        if policies.is_empty() {
            policies.push((NO_PROFILE, &none));
        }
        let profile = policies.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(",");
        self.standing(judge(&policies, call, profile), &call.tool)
    }

    /// `permission`, allowed instead when it asks only for methods a person always allows; a
    /// call that runs code still asks (D202).
    fn standing(&self, permission: Permission, tool: &str) -> Result<Permission, EngineError> {
        let Permission::Ask { profile, methods, runs: false, writes: false, code } = &permission else {
            return Ok(permission);
        };
        if !code.is_empty() {
            return Ok(permission);
        }
        for &method in methods {
            let rule = StandingRule { profile: profile.clone(), tool: tool.to_owned(), method };
            if !self.approval_queue().always_allowed(&rule).map_err(|error| store_error(&error))? {
                return Ok(permission);
            }
        }
        Ok(Permission::Allow)
    }
}

/// How far an agent may go with one field: the least is the most restrictive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Refuse,
    Ask,
    Allow,
}

/// The method an effect that asks is asked and remembered as, until the approvals are keyed by
/// effect: the first one of its methods; the strictest if it has none.
fn representative(effect: Effect) -> Method {
    effect.methods().first().copied().unwrap_or(Method::Delete)
}

/// The policy's answer for `call` under `policies` (name, rules), before always-allow rules;
/// `profile` names them all for an approval. Code to run asks even when every field is
/// allowed (D202).
pub fn judge(policies: &[(&str, &AgentPolicy)], call: &AgentCall, profile: String) -> Permission {
    let run = call.runs.then(|| strictest(policies, |policy| policy.run));
    if let Some((Level::Refuse, name)) = run {
        return Permission::Refuse { rule: format!("{name}: agents.run is deny") };
    }
    let runs = matches!(run, Some((Level::Ask, _)));
    let mut methods = Vec::new();
    for &effect in &call.effects {
        match strictest(policies, |policy| policy.call.of(effect)) {
            (Level::Refuse, name) => {
                return Permission::Refuse { rule: format!("{name}: agents.call.{} is deny", effect.key()) };
            }
            (Level::Ask, _) if !methods.contains(&representative(effect)) => methods.push(representative(effect)),
            _ => {}
        }
    }
    let writes = call.writes.then(|| strictest(policies, |policy| policy.write));
    if let Some((Level::Refuse, name)) = writes {
        return Permission::Refuse { rule: format!("{name}: agents.write is deny") };
    }
    let writes = matches!(writes, Some((Level::Ask, _)));
    if methods.is_empty() && !runs && !writes && call.code.is_empty() {
        Permission::Allow
    } else {
        Permission::Ask { profile, methods, runs, writes, code: call.code.clone() }
    }
}

const fn level(access: Access) -> Level {
    match access {
        Access::Deny => Level::Refuse,
        Access::Ask => Level::Ask,
        Access::Allow => Level::Allow,
    }
}

/// The most restrictive level among `policies` for one field, and the first profile at it. No
/// profile at all is a refusal.
fn strictest<'a>(policies: &[(&'a str, &AgentPolicy)], access: impl Fn(&AgentPolicy) -> Access) -> (Level, &'a str) {
    policies
        .iter()
        .map(|(name, policy)| (level(access(policy)), *name))
        .min_by_key(|(level, _)| *level)
        .unwrap_or((Level::Refuse, NO_PROFILE))
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
