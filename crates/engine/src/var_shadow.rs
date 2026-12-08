//! The notice for a `--set vars.<name>` (or `VIB_VAR_<name>`) value that a file, test or api of
//! the project defines again: its own `vars` win over a config var, so the value never reaches
//! it. `--var` is the flag that does (D871).

use vc_model::{Program, VarDefs};

use crate::settings::Settings;

/// One line for each outside var some level of `program` shadows, naming that level.
pub fn notices(program: &Program, settings: &Settings) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for (name, _) in &settings.vars {
        if seen.contains(&name.as_str()) {
            continue;
        }
        seen.push(name);
        if let Some(level) = shadowing(program, name) {
            found.push(format!(
                "`vars.{name}` set from outside is overridden by {level}; `--var {name}=<value>` wins over every level"
            ));
        }
    }
    found
}

/// The first level below the config whose own `vars` define `name`.
fn shadowing(program: &Program, name: &str) -> Option<String> {
    let defines = |defs: &VarDefs| {
        let named = |var: &vc_model::VarName| program.str(var.sym()) == Some(name);
        defs.values.keys().any(named) || defs.by_profile.values().any(|vars| vars.keys().any(named))
    };
    let label = |kind: &str, sym| program.str(sym).map(|id| format!("{kind} `{id}`"));
    let files = program
        .test_files
        .values()
        .filter(|file| defines(&file.vars))
        .map(|file| label("the test file", file.id.sym()));
    let tests = program.tests.values().filter(|test| defines(&test.vars)).map(|test| label("the test", test.id.sym()));
    let apis = program.apis.values().filter(|api| defines(&api.vars)).map(|api| label("the api", api.id.sym()));
    let groups = program
        .api_groups
        .values()
        .filter(|group| defines(&group.vars))
        .map(|group| label("the api file", group.id.sym()));
    files.chain(tests).chain(apis).chain(groups).flatten().next()
}
