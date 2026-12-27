//! The link stage: every file's unit at once. It checks the ID tables and references between
//! files, follows each spot's vars per profile, and finds `test:` cycles; the build stage then
//! turns the units into the program, and the lint stage checks the lifecycle rules over both.

mod action_keys;
mod agent_loop;
mod ai_budget;
mod ai_keys;
mod ai_load;
mod ai_prices;
mod ai_reads;
mod asks;
mod assets;
mod auth_keys;
mod body_schema;
mod build;
mod callbacks;
mod columns;
mod command_dir;
mod cycles;
mod data;
mod examples;
mod exchange_keys;
mod fakes;
mod flow;
mod grpc;
mod grpc_body;
mod hooks;
mod ids;
mod jwt;
mod layer;
mod matrix;
mod model_scores;
mod path_rule;
mod plugin_blocks;
mod plugin_formats;
mod plugin_schema;
mod plugin_scores;
mod plugin_types;
mod project;
mod prompt_root;
mod protocol_checks;
mod protocol_keys;
mod protocol_needs;
mod reads;
mod refs;
mod reports_dir;
mod rubrics;
mod saves;
mod schedules;
mod score_values;
mod scores;
mod secrets;
mod shadow;
mod shared;
mod sigv4;
mod sim_user;
mod spec_files;
mod summary;
mod summary_labels;
mod summary_needs;
mod template_reads;
mod tls;
mod token_exchange;
mod token_sources;
mod tool_reach;
mod tools;
mod uses;

#[cfg(test)]
mod renames_tests;
#[cfg(test)]
mod test_keys_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wording_tests;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use vc_diagnostics::{Code, Diagnostics, Stage, Stages};
use vc_model::{FileKind, PROTOCOL_KEYS, Program, SchemaNames, SourceFiles, SourcePath, SourceSpan, StringTable};

pub use assets::folder;
pub use body_schema::{is_inline as schema_is_inline, key as schema_key, nodes as schema_nodes};
pub use build::{ProtocolRulesRegistry, ai_blocks, ai_spec, body_path, duration, flag, root_free};
pub use data::{DataWanted, allowed_roots, root_of};
pub use jwt::{ShortSecret, literal_keys as jwt_keys, short_secrets as hmac_short_secrets};
pub use path_rule::{PATH_RULE, close_names};
pub use project::{
    Item, Project, Source, TEST_BLOCKS, actions, first_key, list, one_or_more, protocol, schedules, text, tls_clients,
    whole_lines,
};
pub use reads::{Dated, Listing, Looked, Today};
pub use scores::{entries as score_entries, subjects as score_subjects};
pub use sigv4::{scopes as sigv4_scopes, secrets as sigv4_secrets};
pub use tls::{host_of, literals as tls_literals, masked};
pub use uses::piece_refs;

use crate::cache::CacheEntry;
use crate::graphql::Documents;
use crate::lint::{LintCx, LintRegistry};
use crate::{PluginFormats, PluginScorers, PluginTypes};
use data::Data;

/// What linking found, and the program when nothing is an error.
pub struct Linked {
    /// The link stage's diagnostics.
    pub diagnostics: Diagnostics,
    /// The program, built only when no file and no link check has an error.
    pub program: Option<Arc<Program>>,
    /// The data files the project names that were not given (D173).
    pub data_wanted: Vec<DataWanted>,
    pub hooks_wanted: Vec<SourcePath>,
    /// Where the config writes a client key or passphrase as text, for [`masked`] (D353).
    pub secrets: Vec<SourceSpan>,
    /// The steps that ran: [`Stage::Unit`] and [`Stage::Link`] always, [`Stage::Follow`] when every file was clean
    /// enough, [`Stage::Lint`] when the program was built.
    pub stages: Stages,
}

/// What linking is told besides the units: the names they share, and what the files cannot say.
#[derive(Clone, Copy)]
pub struct World<'w> {
    /// The names the units use.
    pub strings: &'w StringTable,
    /// Today's date in UTC, for the lints that compare dates, which record what they read.
    pub today: &'w Today,
    /// The project's other files, for `$file` paths, recording what is read of them; `None`
    /// leaves them unchecked.
    pub assets: Option<&'w Listing<'w>>,
    /// The secret names `.env.schema` declares; `None` leaves V2106 and V2107 out.
    pub secrets: Option<&'w SchemaNames>,
    /// The files that may hold `callback:<id>` functions (D1071).
    pub callback_files: &'w BTreeSet<SourcePath>,
    /// The api types the project's plugins add (D1165).
    pub plugin_types: &'w PluginTypes,
    /// The scorers the project's scorer plugins add (D1399).
    pub plugin_scorers: &'w PluginScorers,
    /// The response formats the project's format plugins add (D1431).
    pub plugin_formats: &'w PluginFormats,
}

/// Links the units in `entries`, whose spans point into `files`.
///
/// The ID, reference, `$file` (when `world` lists the assets), dataset, example column and
/// profile checks always run; the data files named but not given are listed in
/// [`Linked::data_wanted`]. The checks that follow vars and reuse run,
/// and the program is built, only when no file has an error of its own, since a broken file's
/// items may be missing. The lints run over a built program; an error among them drops it.
pub fn link(entries: &[CacheEntry], files: &SourceFiles, world: &World<'_>) -> Linked {
    let (sources, unreadable) = sources(entries, files);
    let clean = migrating_only(entries);
    let added = (world.plugin_types, world.plugin_scorers, world.plugin_formats);
    let project = Project::new(sources, world.strings, unreadable).adding(added);
    let (data, mut diagnostics) = Data::new(&project, (entries, files), world.assets);
    let data_wanted = data.wanted(&project, world.assets);
    let hooks = hooks::link(&project, (entries, files), world);
    let hooks_wanted = hooks.wanted;
    diagnostics.extend(hooks.diagnostics);
    always(&project, (&data, files, world), &mut diagnostics);
    let secrets = tls::secrets(&project, (entries, files));
    diagnostics.stamp(Stage::Link);
    let mut stages = Stages::from([Stage::Unit, Stage::Link]);
    if !clean {
        return Linked { diagnostics, program: None, data_wanted, hooks_wanted, secrets, stages };
    }
    stages.insert(Stage::Follow);
    follow(&project, &data, &mut diagnostics);
    let program = if diagnostics.has_errors() || !all_error_free(entries) {
        None
    } else {
        let none = SchemaNames::default();
        build::program((&project, &data), (files.clone(), hooks.modules), world.secrets.unwrap_or(&none))
    };
    if let Some(program) = &program {
        diagnostics.extend(lints((&project, data.documents()), program, world.today));
        stages.insert(Stage::Lint);
    }
    let program = program.filter(|_| !diagnostics.has_errors());
    Linked { diagnostics, program, data_wanted, hooks_wanted, secrets, stages }
}

/// The checks that follow vars, `test:` references and reuse through the project.
fn follow(project: &Project<'_>, data: &Data<'_>, diagnostics: &mut Diagnostics) {
    diagnostics.extend(flow::check(project, data));
    cycles::check(project, diagnostics);
    shared::check(project, diagnostics);
    diagnostics.stamp(Stage::Follow);
}

/// The ID, reference, asset, data, key and profile checks, which run whether or not a file has
/// an error of its own.
/// Whether every unit's only errors are V1019. The unit's tree is already migrated in memory
/// (`stage::unit_seen`), so such a unit links as if its old spellings were fixed, and its link-stage
/// V1019s show beside the key-level ones in one pass.
#[must_use]
pub fn migrating_only(entries: &[CacheEntry]) -> bool {
    entries.iter().filter_map(|entry| entry.unit.as_deref()).all(|unit| migrating(&unit.diagnostics))
}

fn migrating(diagnostics: &Diagnostics) -> bool {
    diagnostics.iter().filter(|found| found.is_error()).all(|found| found.code == Code::V1019)
}

/// Whether no unit has an error at all, V1019 included: a file with an old spelling builds no program.
fn all_error_free(entries: &[CacheEntry]) -> bool {
    entries.iter().filter_map(|entry| entry.unit.as_deref()).all(|unit| !unit.diagnostics.has_errors())
}

fn always(
    project: &Project<'_>,
    (data, files, world): (&Data<'_>, &SourceFiles, &World<'_>),
    diagnostics: &mut Diagnostics,
) {
    ids::check(project, diagnostics);
    refs::check(project, diagnostics);
    diagnostics.extend(world.assets.map(|assets| assets::check(project, files, assets)).unwrap_or_default());
    diagnostics.extend(world.assets.map(|assets| spec_files::check(project, files, assets)).unwrap_or_default());
    diagnostics.extend(columns::check(project, data));
    diagnostics.extend(data::unknown(project, data));
    diagnostics.extend(fakes::check(project));
    diagnostics.extend(auth_keys::check(project));
    diagnostics.extend(jwt::check(project));
    diagnostics.extend(token_exchange::check(project));
    diagnostics.extend(token_sources::check(project));
    diagnostics.extend(tls::check(project));
    diagnostics.extend(plugin_types::check(project));
    diagnostics.extend(protocol_keys::check(project, &PROTOCOL_KEYS));
    ai_checks(project, data, diagnostics);
    diagnostics.extend(protocol_needs::check(project));
    diagnostics.extend(protocol_checks::check(project, data.documents()));
    diagnostics.extend(grpc::check(project, &grpc::Given { data, files, assets: world.assets }));
    diagnostics.extend(reports_dir::check(project));
    diagnostics.extend(command_dir::check(project));
    diagnostics.extend(schedules::check(project));
    diagnostics.extend(shared::profiles(project));
    diagnostics.extend(world.secrets.map(|names| secrets::check(project, &names.declared)).unwrap_or_default());
}

/// The checks of [`always`] from the `ai` keys to the `tools` maps, in their order. What the
/// templates read and the apis a model is asked through are found once, for every check that
/// needs them.
fn ai_checks(project: &Project<'_>, data: &Data<'_>, diagnostics: &mut Diagnostics) {
    let reads = template_reads::of(project);
    let models = model_scores::model_apis(project, &reads);
    diagnostics.extend(ai_keys::check(project));
    diagnostics.extend(plugin_formats::check(project));
    diagnostics.extend(ai_prices::check(project));
    diagnostics.extend(ai_budget::check(project));
    diagnostics.extend(ai_reads::check(project, &reads));
    diagnostics.extend(scores::check(project));
    diagnostics.extend(plugin_scores::check(project));
    diagnostics.extend(model_scores::check(project, data, &models));
    diagnostics.extend(summary::check(project, data));
    diagnostics.extend(matrix::check(project, data));
    diagnostics.extend(prompt_root::check(project, &models));
    diagnostics.extend(asks::check(project, &models, &reads));
    diagnostics.extend(ai_load::check(project));
    diagnostics.extend(exchange_keys::check(project));
    diagnostics.extend(action_keys::check(project));
    diagnostics.extend(agent_loop::check(project, &models, &reads));
    diagnostics.extend(sim_user::check(project));
    diagnostics.extend(tools::check(project, data, &models));
}

/// The lifecycle and convention lints over a project whose program was built.
fn lints((project, documents): (&Project<'_>, &Documents<'_>), program: &Program, today: &Today) -> Diagnostics {
    let rules = ProtocolRulesRegistry::builtin();
    let operations = documents.operations(project);
    let cx = LintCx { project, program, rules: &rules, documents, operations: &operations, today };
    let mut diagnostics = LintRegistry::builtin().run(&cx);
    diagnostics.extend(LintRegistry::conventions().run(&cx));
    diagnostics.stamp(Stage::Lint);
    diagnostics
}

/// The files with a tree, and the IDs of those the per-file stages could not read cleanly.
fn sources<'a>(entries: &'a [CacheEntry], files: &'a SourceFiles) -> (Vec<Source<'a>>, HashSet<String>) {
    let mut sources = Vec::with_capacity(entries.len());
    let mut unreadable = HashSet::new();
    for entry in entries {
        let (Some(unit), Some(file)) = (entry.unit.as_deref(), files.get(entry.file)) else { continue };
        let Some(kind) = unit.kind else { continue };
        if !migrating(&unit.diagnostics) {
            unreadable.insert(if kind == FileKind::Config {
                String::new()
            } else {
                project::file_id(file.path.as_str(), kind)
            });
        }
        sources.extend(Source::new(entry.file, file, unit));
    }
    (sources, unreadable)
}
