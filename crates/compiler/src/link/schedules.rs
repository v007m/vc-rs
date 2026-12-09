//! The config's `schedules` (D520, D700): each `cron` is five fields the scheduler and GitHub
//! Actions both read (V2317). Their IDs are checked with the config's other IDs (V2001), and
//! each is a camelCase word of at most [`LONGEST_ID`] characters (V2323); their profiles are
//! checked with every other profile reference (V2002).

use vc_diagnostics::{Code, Diagnostic, Diagnostics};
use vc_model::Cron;
use vc_parser::Node;

use super::project;
use super::project::Project;

/// The longest schedule ID: its run's handle, `schedule-<id>`, fits the 64 characters a handle
/// may have (D1013).
const LONGEST_ID: usize = 64 - "schedule-".len();

/// Checks the config's `schedules`.
pub fn check(project: &Project<'_>) -> Diagnostics {
    let Some(config) = project.config() else { return Diagnostics::default() };
    let schedules = project::schedules(config.root);
    let crons = schedules.iter().filter_map(|schedule| schedule.get("cron")).filter_map(cron);
    let ids = schedules.iter().filter_map(|schedule| schedule.get("id")).filter_map(bad_id);
    crons.chain(ids).collect()
}

/// V2323 when the written `id` is not a camelCase word of at most [`LONGEST_ID`] characters,
/// which is what a run's handle, the exported workflow's file name and the web UI take.
fn bad_id(node: &Node) -> Option<Diagnostic> {
    let id = node.as_str()?;
    let count = id.chars().count();
    let (camel, short) = (crate::naming::is_camel_id(id), count <= LONGEST_ID);
    let label = match (camel, short) {
        (true, true) => return None,
        (true, false) => format!("{count} characters; at most {LONGEST_ID}"),
        (false, _) => "not a camelCase word: a lowercase letter, then letters and digits".to_owned(),
    };
    let message = format!("schedule ID `{id}` is not a camelCase word of at most {LONGEST_ID} characters");
    Some(Diagnostic::new(Code::V2323, node.span, message).label(label).help(id_help(id)))
}

/// How to fix a bad schedule ID, with the camelCase form of `id` when it has one that fits.
fn id_help(id: &str) -> String {
    let camel = crate::naming::camel_id(id);
    let fitting = !camel.is_empty() && camel != id && camel.chars().count() <= LONGEST_ID;
    let such = if fitting { format!(", such as `{camel}`") } else { String::new() };
    format!(
        "rename it to a camelCase word of at most {LONGEST_ID} characters{such}: `schedule-<id>` names its run \
         for `Cancel` and `vibranium-<id>.yml` its exported workflow; free text goes in `name`"
    )
}

/// V2317 when the written `cron` is not five cron fields, labelled with what is wrong.
fn cron(node: &Node) -> Option<Diagnostic> {
    let written = node.as_str()?;
    let reason = Cron::parse(written).err()?;
    let help = "write minute, hour, day of the month, month and day of the week in UTC, such as `0 2 * * 1-5` \
                (02:00 on weekdays); each is `*`, a number, `a-b`, a step (`*/n`, `a-b/n` or `a/n`, which runs from `a` to the top of the field) or a list joined with `,`";
    let diagnostic = Diagnostic::new(Code::V2317, node.span, format!("`{written}` is not a cron")).label(reason);
    Some(diagnostic.help(help))
}
