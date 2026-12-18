//! The response formats the project's format plugins add, as the compiler takes them (D1431):
//! each format `vibranium.lock` records, and whether a run can use its plugin. A built-in format
//! always wins (D1428): a hand-edited lock that gives a format a built-in's name, or `plugin`,
//! has it left out, with a notice; of two plugins adding one name, the first is kept.

use vc_compiler::{PluginFormatInput, PluginFormats};
use vc_model::AiFormatName;

use crate::plugin_lock_view::LockedView;

/// The formats the locked plugins in `views` add, the first plugin's where two name one; a name
/// a built-in has is left out, with a notice added to `notices`.
pub fn added(views: &[LockedView], notices: &mut Vec<String>) -> PluginFormats {
    let mut formats = PluginFormats::new();
    for view in views {
        for name in &view.entry.formats {
            if built_in(name) {
                let plugin = &view.entry.id;
                notices.push(format!(
                    "vibranium.lock gives plugin `{plugin}` the format `{name}`, a built-in format's name; the built-in is used"
                ));
                continue;
            }
            let input = || PluginFormatInput { plugin: view.entry.id.clone(), state: view.state.clone() };
            formats.entry(name.clone()).or_insert_with(input);
        }
    }
    formats
}

/// Whether `name` is a built-in format's, or `plugin`, which vc keeps for plugin formats.
fn built_in(name: &str) -> bool {
    AiFormatName::from_key(name).is_some() || name == AiFormatName::Plugin.key()
}

#[cfg(test)]
#[path = "plugin_formats_tests.rs"]
mod tests;
