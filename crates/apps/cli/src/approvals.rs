//! `vc approvals` and `vc approve <id>`: the agent calls waiting for a person (D195).

use std::io::Write;
use std::path::Path;

use clap::Args;
use vc_engine::{Approval, ApprovalId, ApprovalStatus, Effect, Verdict};

use crate::stdout;
use crate::{Outcome, project};

/// `vc approvals`.
#[derive(Args)]
pub struct ApprovalsArgs {
    /// Also lists the requests already decided or expired.
    #[arg(long)]
    all: bool,
}

/// `vc approve <id>`.
#[derive(Args)]
pub struct ApproveArgs {
    /// The request to decide, as `vc approvals` lists it (`3` or `#3`).
    id: String,
    /// Also allows calls like it (same profile, tool and effect: read, change or delete) from now on. A write,
    /// or a run that reaches a `command:` or `function:` action, still asks every time.
    #[arg(long, conflicts_with = "deny")]
    always: bool,
    /// Refuses the call instead.
    #[arg(long)]
    deny: bool,
}

/// `vc approvals [--all]`: exit 0 listed, 2 the history cannot be read.
pub fn list(args: &ApprovalsArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    Ok(match located.engine.approvals_list(!args.all) {
        Ok(approvals) if approvals.is_empty() => {
            writeln!(stdout::out(), "{}", if args.all { "no requests" } else { "no requests waiting" })?;
            Outcome::Done
        }
        Ok(approvals) => {
            let mut out = stdout::out();
            for approval in &approvals {
                writeln!(out, "{}", row(approval, args.all))?;
            }
            Outcome::Done
        }
        Err(error) => Outcome::Engine(error),
    })
}

/// `vc approve <id> [--always | --deny]`: exit 0 decided, 2 unknown or already decided.
pub fn approve(args: &ApproveArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let Some(id) = request_number(&args.id) else {
        let help = "pass the number `vc approvals` lists, such as `vc approve 3`";
        return Ok(Outcome::Helped(format!("`{}` is not a request number", args.id), Some(help.to_owned())));
    };
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let verdict = match (args.always, args.deny) {
        (true, _) => Verdict::AlwaysAllow,
        (_, true) => Verdict::Deny,
        _ => Verdict::Approve,
    };
    Ok(match located.engine.approvals_decide(ApprovalId::new(id), verdict) {
        Ok(done) => {
            writeln!(stdout::out(), "{}", decided(id, verdict, &done.kept))?;
            Outcome::Done
        }
        Err(error) => Outcome::Engine(error),
    })
}

/// The request number in `text`: `3`, or `#3` as `vc approvals` lists it.
fn request_number(text: &str) -> Option<u64> {
    text.strip_prefix('#').unwrap_or(text).parse().ok()
}

/// `#3  claude  call_api  staging  delete  DELETE users#remove`, with the effects it asks for (none for a
/// write or code) and the status when `all`.
fn row(approval: &Approval, all: bool) -> String {
    let request = &approval.request;
    let effects = request.effects.iter().map(|effect| effect.key()).collect::<Vec<_>>().join("+");
    let effects = if effects.is_empty() { String::new() } else { format!("  {effects}") };
    let line = format!(
        "#{}  {}  {}  {}{effects}  {}",
        approval.id, request.agent, request.tool, request.profile, request.summary
    );
    if all { format!("{line}  ({})", status(approval.status)) } else { line }
}

const fn status(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "waiting",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Denied => "denied",
        ApprovalStatus::Expired => "expired",
    }
}

/// What deciding request `id` did; `kept`, the effects an always-allow kept a rule for. A request
/// that asked for no effect asked for a write or for code, which no rule covers (D202).
fn decided(id: u64, verdict: Verdict, kept: &[Effect]) -> String {
    match verdict {
        Verdict::Approve => format!("✓ approved request #{id}"),
        Verdict::AlwaysAllow if kept.is_empty() => {
            format!("✓ approved request #{id} once; no rule kept: a write or a run that reaches code asks every time")
        }
        Verdict::AlwaysAllow => {
            let effects = kept.iter().map(|effect| effect.key()).collect::<Vec<_>>().join(", ");
            format!("✓ approved request #{id}, and {effects} calls like it from now on; a write or code still asks")
        }
        Verdict::Deny => format!("✓ denied request #{id}"),
    }
}
