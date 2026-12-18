//! The scorers the project's scorer plugins add, as the compiler takes them (D1399): each scorer
//! `vibranium.lock` records, with what it scores and the schema its installed manifest gives,
//! and whether a run can use its plugin. A built-in scorer always wins (D1396): a hand-edited
//! lock that gives a scorer a built-in's name, or `plugin`, has it left out, with a notice.

use vc_compiler::{PluginScorerInput, PluginScorers};
use vc_model::{PluginScorerOf, ScorerName};

use crate::plugin_lock_view::LockedView;

/// The scorers the locked plugins in `views` add, the first plugin's where two name one; a name
/// a built-in has is left out, with a notice added to `notices`.
pub fn added(views: &[LockedView], notices: &mut Vec<String>) -> PluginScorers {
    let mut scorers = PluginScorers::new();
    for view in views {
        for name in &view.entry.scorers {
            if built_in(name) {
                let plugin = &view.entry.id;
                notices.push(format!(
                    "vibranium.lock gives plugin `{plugin}` the scorer `{name}`, a built-in scorer's name; the built-in is used"
                ));
                continue;
            }
            scorers.entry(name.clone()).or_insert_with(|| input(view, name));
        }
    }
    scorers
}

/// Whether `name` is a built-in scorer's, or `plugin`, which vc keeps for plugin scores.
fn built_in(name: &str) -> bool {
    ScorerName::from_key(name).is_some() || name == ScorerName::Plugin.key()
}

/// The scorer `name` the plugin in `view` adds; one not installed scores text, unchecked.
fn input(view: &LockedView, name: &str) -> PluginScorerInput {
    let declared = view.manifest.as_ref().and_then(|manifest| manifest.scorers.iter().find(|added| added.name == name));
    PluginScorerInput {
        plugin: view.entry.id.clone(),
        schema: declared.map(|added| added.schema.clone()),
        of: declared.map_or(PluginScorerOf::Text, |added| added.of),
        state: view.state.clone(),
    }
}

#[cfg(test)]
#[path = "plugin_scorers_tests.rs"]
mod tests;
