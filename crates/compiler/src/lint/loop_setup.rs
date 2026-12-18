//! V4027: a loop's setup that cannot do what it says (D1370, D1375). The request's literal
//! `tools` declares a tool that `tools` does not answer, so the model's call gets an error
//! result; an entry answers a tool no declaration names, so the model never calls it; or a
//! `call:` tool's api changes or deletes and no profile's `agents.call` allows that, so vc
//! refuses it under every profile. A body whose tools are a template is not read.

use vc_diagnostics::{Code, Diagnostic};
use vc_model::{Access, Action, ActionKind, AgentLoop, Api, Effect, Program, SourceSpan, ToolSource};

use super::{Lint, LintCx};

/// Reports each loop whose tools and declarations disagree, and each `call:` tool no profile allows.
pub struct LoopSetup;

impl Lint for LoopSetup {
    fn code(&self) -> Code {
        Code::V4027
    }

    fn check(&self, cx: &LintCx<'_, '_>) -> Vec<Diagnostic> {
        let program = cx.program;
        let mut found: Vec<Diagnostic> = Vec::new();
        for action in &program.actions {
            let (Some(looped), ActionKind::Call(api)) = (&action.agent_loop, &action.kind) else { continue };
            let Some(api) = program.apis.get(api) else { continue };
            for diagnostic in declared(action, api, looped).into_iter().chain(refused(program, looped)) {
                if !found.contains(&diagnostic) {
                    found.push(diagnostic);
                }
            }
        }
        found
    }
}

/// The declared tools `tools` does not answer, and the entries no declaration names.
fn declared(action: &Action, api: &Api, looped: &AgentLoop) -> Vec<Diagnostic> {
    let Some(names) = crate::declared_tools(api, action.body.as_ref()) else { return Vec::new() };
    let unanswered = names.iter().filter(|name| !looped.tools.contains_key(name.as_str())).map(|name| {
        let message = format!("the request declares the tool `{name}`, which `tools` does not answer");
        setup(looped.span, message, format!("add `tools.{name}`, or remove it from the request's `tools`"))
    });
    let mut found: Vec<Diagnostic> = unanswered.collect();
    let undeclared = looped.tools.iter().filter(|(name, _)| !names.contains(name));
    found.extend(undeclared.map(|(name, tool)| {
        let message = format!("`tools.{name}` answers a tool the request does not declare");
        setup(
            tool.span,
            message,
            "the model calls only the tools its request declares: declare it, or remove the entry".to_owned(),
        )
    }));
    found
}

/// Each `call:` tool whose api changes or deletes when no profile allows that effect.
fn refused(program: &Program, looped: &AgentLoop) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, tool) in &looped.tools {
        let ToolSource::Call(call) = &tool.source else { continue };
        let at = usize::try_from(call.action.index()).ok();
        let Some(ActionKind::Call(id)) = at.and_then(|at| program.actions.get(at)).map(|action| &action.kind) else {
            continue;
        };
        let Some(api) = program.apis.get(id) else { continue };
        let shown = program.str(id.sym()).unwrap_or_default();
        let denied =
            crate::effects(api).into_iter().filter(|effect| *effect != Effect::Read && !allowed(program, *effect));
        found.extend(denied.map(|effect| {
            let word = effect.key();
            let message = format!("`tools.{name}` calls `{shown}`, which can {word}, and no profile allows `agents.call.{word}`");
            let help = format!("vc refuses the call under every profile: allow it in a test profile, `agents: {{call: {{{word}: allow}}}}`");
            setup(tool.span, message, help)
        }));
    }
    found
}

/// Whether some profile's `agents.call` allows `effect`.
fn allowed(program: &Program, effect: Effect) -> bool {
    program.profiles.values().any(|profile| profile.agents.call.of(effect) == Access::Allow)
}

fn setup(span: SourceSpan, message: String, help: String) -> Diagnostic {
    Diagnostic::new(Code::V4027, span, message).label("the loop cannot do this").help(help)
}
