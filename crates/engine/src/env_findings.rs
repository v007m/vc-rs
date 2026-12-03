//! What the process environment and the project's `.env` get wrong: V4018 for an old `VIB_*`
//! name and V4020 for a `VC_*` name vc does not read. A run prints them as notices; `vc check`
//! reports them as diagnostics, counted, on the `.env` line or on `<environment>`.

use vc_adapter_system::{DotEnv, old_names, read_vc_names, successor, unread_vc_names};
use vc_diagnostics::{Code, Diagnostic};
use vc_interfaces::{Environment, content_hash};
use vc_model::{Pos, Program, SourceFile, SourceFiles, SourcePath, SourceSpan};

use crate::settings;

/// The pseudo-file a name from the process environment is reported on.
const ENVIRONMENT: &str = "<environment>";

/// One name that is set and not read as written: the name only, never its value.
pub struct EnvFinding {
    pub code: Code,
    pub name: String,
    pub message: String,
    pub help: String,
    /// What joins the message and the help in the notice a run prints.
    joiner: &'static str,
}

impl EnvFinding {
    /// The notice a run prints: `V4020: <message>; <help>`.
    pub fn notice(&self) -> String {
        format!("{}: {}{}{}", self.code, self.message, self.joiner, self.help)
    }
}

/// The findings for the names `process` and `dot_env` set, with the case-only mismatches of
/// `VC_VAR_` names against the vars `program` declares.
pub fn findings(process: &dyn Environment, dot_env: &DotEnv, program: Option<&Program>) -> Vec<EnvFinding> {
    let process_names = process.names();
    let dotted = dot_env.vars().iter().map(|(name, _)| name.as_str());
    let names: Vec<&str> = process_names.iter().map(String::as_str).chain(dotted).collect();
    let mut found = old_prefix(&names);
    found.extend(unread_vc(&names));
    found.extend(wrong_case(&names, program));
    found
}

/// The notices of `findings`.
pub fn notices(findings: &[EnvFinding]) -> Vec<String> {
    findings.iter().map(EnvFinding::notice).collect()
}

fn old_prefix(names: &[&str]) -> Vec<EnvFinding> {
    old_names(names.iter().copied())
        .into_iter()
        .map(|name| {
            let help = successor(&name)
                .map_or_else(|| "and vc reads no `VC_` name for it".to_owned(), |new| format!("rename it `{new}`"));
            let message = format!("`{name}` is set; the prefix is now `VC_`");
            EnvFinding { code: Code::V4018, name, message, help, joiner: ": " }
        })
        .collect()
}

fn unread_vc(names: &[&str]) -> Vec<EnvFinding> {
    let known: Vec<&str> = read_vc_names().collect();
    let finding = |name: String| {
        let help = unread_help(&name, &known);
        let message = format!("`{name}` is set, but vc does not read a variable of that name");
        EnvFinding { code: Code::V4020, name, message, help, joiner: "; " }
    };
    unread_vc_names(names.iter().copied()).into_iter().map(finding).collect()
}

/// What to write instead of the unread `name`: `VC_PROFILES` for `VC_PROFILE`, which is vc's output
/// to Varlock, else the closest name vc reads.
fn unread_help(name: &str, known: &[&str]) -> String {
    if name == vc_model::PROFILE_VARIABLE {
        return "it is what vc gives Varlock; to choose a profile set `VC_PROFILES`".to_owned();
    }
    if let Some(new) = renamed_name(name) {
        return format!("did you mean `{new}`?");
    }
    let near = vc_planner::closest(name, known.iter().copied());
    near.first().map_or_else(
        || "see the vc-variables page for the names it reads".to_owned(),
        |near| format!("did you mean `{near}`?"),
    )
}

/// The `VC_` name of the setting that the old key `name` spells was renamed to (D877, D878):
/// `VC_DEFAULTS_RETRY_MAX` for `VC_DEFAULTS_RETRY_ATTEMPTS`.
fn renamed_name(name: &str) -> Option<String> {
    let (_, new) = settings::OLD_KEYS.iter().find(|(old, _)| settings::vc_spelling(old) == name)?;
    Some(settings::vc_spelling(new))
}

/// V4020 for a `VC_VAR_<name>` that matches no declared var except in case: it sets a var no
/// file reads.
fn wrong_case(names: &[&str], program: Option<&Program>) -> Vec<EnvFinding> {
    let Some(program) = program else { return Vec::new() };
    let declared = declared_vars(program);
    let mut vars: Vec<(&str, &str)> =
        names.iter().filter_map(|name| Some((*name, name.strip_prefix("VC_VAR_")?))).collect();
    vars.sort_unstable();
    vars.dedup();
    let finding = |(name, var): (&str, &str)| {
        if declared.iter().any(|declared| declared == var) {
            return None;
        }
        let near = declared.iter().find(|declared| declared.eq_ignore_ascii_case(var))?;
        let message = format!("`{name}` is set, but the var is `{near}`, and a name is read as written");
        let help = format!("did you mean `VC_VAR_{near}`?");
        Some(EnvFinding { code: Code::V4020, name: name.to_owned(), message, help, joiner: "; " })
    };
    vars.into_iter().filter_map(finding).collect()
}

/// The names of the vars the config and its profiles declare.
fn declared_vars(program: &Program) -> Vec<String> {
    let defs = &program.config.vars;
    let profile_vars = program.profiles.values().flat_map(|profile| profile.vars.keys());
    let keys = defs.values.keys().chain(defs.by_profile.values().flat_map(|vars| vars.keys())).chain(profile_vars);
    keys.filter_map(|key| program.str(key.sym()).map(str::to_owned)).collect()
}

/// `findings` as warnings: a `.env` name on its line of `.env`, any other on `<environment>`.
/// `dot_env_text` is added to `files` with every value dropped, so the report never holds one.
pub fn diagnostics(findings: &[EnvFinding], dot_env_text: Option<&str>, files: &mut SourceFiles) -> Vec<Diagnostic> {
    if findings.is_empty() {
        return Vec::new();
    }
    let environment = pseudo_file(files, ENVIRONMENT, String::new());
    let dot_env = dot_env_text.map(names_only).and_then(|text| pseudo_file(files, ".env", text));
    let mut found = Vec::new();
    for finding in findings {
        let at = dot_env.as_ref().and_then(|(id, text)| Some((*id, line_of(text, &finding.name)?)));
        let span = at.or_else(|| environment.as_ref().map(|(id, _)| (*id, (1, 0)))).map(|(id, (line, offset))| {
            let start = Pos::new(line, 1, offset);
            SourceSpan::new(
                id,
                start,
                Pos::new(
                    line,
                    1 + u32::try_from(finding.name.chars().count()).unwrap_or(1),
                    offset + finding.name.len(),
                ),
            )
        });
        if let Some(span) = span {
            found.push(Diagnostic::new(finding.code, span, finding.message.clone()).help(finding.help.clone()));
        }
    }
    found
}

fn pseudo_file(files: &mut SourceFiles, path: &str, text: String) -> Option<(vc_model::SourceFileId, String)> {
    let path = SourcePath::new(path).ok()?;
    let hash = content_hash(text.as_bytes());
    let id = files.push(SourceFile { path, text: text.clone(), hash }).ok()?;
    Some((id, text))
}

/// `text` with each assignment cut to `NAME=`; lines and their numbers stay.
fn names_only(text: &str) -> String {
    let cut = |line: &str| match line.split_once('=') {
        Some((name, _)) if !line.trim_start().starts_with('#') => format!("{}=", name.trim_end()),
        _ => String::new(),
    };
    text.lines().map(cut).collect::<Vec<_>>().join("\n") + "\n"
}

/// The line (from 1) and byte offset of the line that assigns `name` in `text`.
fn line_of(text: &str, name: &str) -> Option<(u32, usize)> {
    let mut offset = 0;
    for (index, line) in text.lines().enumerate() {
        let bare = line.trim_start().strip_prefix("export ").unwrap_or_else(|| line.trim_start());
        if bare.split_once('=').is_some_and(|(found, _)| found.trim() == name) {
            return Some((u32::try_from(index + 1).ok()?, offset));
        }
        offset += line.len() + 1;
    }
    None
}
