//! `vc plugin add <source>`, `vc plugin list` and `vc plugin remove <id>`: plugins and what
//! `vibranium.lock` lets them reach.

use std::io::{IsTerminal, Write};
use std::path::Path;

use clap::{Args, Subcommand};
use vc_engine::{Engine, PluginListing, PluginManifest, PluginOffer, PluginPermissions};

use crate::stdout;
use crate::{Outcome, changes, project};

/// `vc plugin …`.
#[derive(Args)]
pub struct PluginArgs {
    #[command(subcommand)]
    command: PluginCommand,
}

#[derive(Subcommand)]
enum PluginCommand {
    /// Fetches a plugin, shows what it asks to reach, and on approval installs it and records
    /// that in `vibranium.lock`.
    Add {
        /// Where it comes from: `npm:<package>[@<range>]` or `path:<folder>`.
        source: String,
        /// Approves what it asks to reach without asking; needed when stdin is not a terminal.
        #[arg(long)]
        yes: bool,
    },
    /// Lists the plugins, what each may reach, and whether a run can use it.
    List,
    /// Removes a plugin from the config and `vibranium.lock`, and uninstalls it.
    Remove {
        /// The plugin's ID, as `vc plugin list` shows it.
        id: String,
    },
}

/// `vc plugin add|list|remove`: exit 0 done, 2 refused, declined or not approved.
pub fn run(args: &PluginArgs, project: Option<&Path>) -> anyhow::Result<Outcome> {
    let located = match project::locate(project)? {
        Ok(located) => located,
        Err(outcome) => return Ok(outcome),
    };
    let engine = &located.engine;
    match &args.command {
        PluginCommand::Add { source, yes } => add(engine, source, *yes),
        PluginCommand::List => list(engine),
        PluginCommand::Remove { id } => {
            Ok(changes::write(engine, engine.plugin_remove(id), &format!("✓ removed plugin {id}")))
        }
    }
}

/// Fetches, shows the offer on stderr, and installs it once approved.
fn add(engine: &Engine, source: &str, yes: bool) -> anyhow::Result<Outcome> {
    let offer = match engine.plugin_fetch(source) {
        Ok(offer) => offer,
        Err(error) => return Ok(Outcome::Engine(error)),
    };
    eprint!("{}", offered(&offer));
    let approved = if yes {
        true
    } else if std::io::stdin().is_terminal() {
        changes::confirm("Approve what it asks to reach?")?
    } else {
        engine.plugin_decline(&offer);
        let help = Some("pass --yes to approve what it asks to reach".to_owned());
        return Ok(Outcome::Helped("cannot ask for approval: stdin is not a terminal".to_owned(), help));
    };
    if !approved {
        engine.plugin_decline(&offer);
        return Ok(Outcome::Refused(format!("plugin {} not added", offer.manifest.id)));
    }
    let id = &offer.manifest.id;
    Ok(changes::write(engine, engine.plugin_approve(&offer), &format!("✓ added plugin {id} from {source}")))
}

/// `report 1.0.0 · reporter plugin from path:plugin`, then the api types, scorers or formats it
/// adds, if any, what it asks to reach and a `warning:` line for each thing a run will trip over.
fn offered(offer: &PluginOffer) -> String {
    let manifest = &offer.manifest;
    let args = manifest.args.iter().map(String::as_str);
    let runs: Vec<&str> = std::iter::once(manifest.command.as_str()).chain(args).collect();
    let warnings = offer.warnings.iter().fold(String::new(), |mut out, warning| {
        out.push_str("  warning: ");
        out.push_str(warning);
        out.push('\n');
        out
    });
    format!(
        "{} {} · {} plugin from {} ({})\n  runs: {}\n{}  asks to reach: {}\n{warnings}",
        manifest.id,
        manifest.version,
        manifest.kind.name(),
        offer.source,
        offer.resolved,
        runs.join(" "),
        adds(manifest),
        reach(&manifest.permissions)
    )
}

/// The lines of what `manifest` adds: `  adds api types: kv` (D1165),
/// `  adds scorers: toxicity (scores text)` (D1395) or
/// `  adds formats: gemini-array (reads whole bodies)` (D1427); nothing when it adds none.
fn adds(manifest: &PluginManifest) -> String {
    let scored = manifest.scorers.iter().map(|scorer| format!("{} (scores {})", scorer.name, scorer.of.word()));
    let read = manifest.formats.iter().map(|format| format!("{} (reads whole bodies)", format.name));
    let lines = [("api types", types(manifest)), ("scorers", joined(scored)), ("formats", joined(read))];
    lines.into_iter().filter_map(|(what, names)| Some(format!("  adds {what}: {}\n", names?))).collect()
}

/// The api types `manifest` adds, as `kv, kvadmin`; none when it adds none (D1165).
fn types(manifest: &PluginManifest) -> Option<String> {
    joined(manifest.types.iter().map(|plugin_type| plugin_type.name.clone()))
}

/// The scorers `manifest` adds, as `toxicity, pii`; none when it adds none (D1395).
fn scorers(manifest: &PluginManifest) -> Option<String> {
    joined(manifest.scorers.iter().map(|scorer| scorer.name.clone()))
}

/// The formats `manifest` adds, as `gemini-array, ndjson`; none when it adds none (D1427).
fn formats(manifest: &PluginManifest) -> Option<String> {
    joined(manifest.formats.iter().map(|format| format.name.clone()))
}

/// What a manifest adds of one kind, as [`types`] reads it.
type Added = fn(&PluginManifest) -> Option<String>;

/// `names` joined with commas; none when there are none.
fn joined(names: impl Iterator<Item = String>) -> Option<String> {
    let names: Vec<String> = names.collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// `vc plugin list`: one line for each plugin.
fn list(engine: &Engine) -> anyhow::Result<Outcome> {
    let mut out = stdout::out();
    match engine.plugin_list() {
        Ok(listed) if listed.is_empty() => writeln!(out, "no plugins; `vc plugin add <source>` adds one")?,
        Ok(listed) => {
            for plugin in &listed {
                writeln!(out, "{}", row(plugin))?;
            }
        }
        Err(error) => return Ok(Outcome::Engine(error)),
    }
    Ok(Outcome::Done)
}

/// `report  reporter 1.0.0  path:plugin  ready  may reach: secret reportToken`, and for an
/// executor plugin the api types it adds (`  api types: kv`), for a scorer plugin its scorers
/// (`  scorers: toxicity`), for a format plugin its formats (`  formats: gemini-array`).
fn row(plugin: &PluginListing) -> String {
    let kind = plugin
        .manifest
        .as_ref()
        .map_or_else(|| "-".to_owned(), |manifest| format!("{} {}", manifest.kind.name(), manifest.version));
    let granted = reach(&plugin.granted);
    let lists: [(&str, Added); 3] = [("api types", types), ("scorers", scorers), ("formats", formats)];
    let added: String = lists
        .into_iter()
        .filter_map(|(what, names)| Some(format!("  {what}: {}", names(plugin.manifest.as_ref()?)?)))
        .collect();
    format!("{}  {kind}  {}  {}  may reach: {granted}{added}", plugin.id, plugin.source, plugin.state)
}

/// `network api.acme.io, secret reportToken`, or `nothing`.
fn reach(permissions: &PluginPermissions) -> String {
    let none = PluginPermissions::default();
    let all = permissions.beyond(&none);
    if all.is_empty() { "nothing".to_owned() } else { all.join(", ") }
}
