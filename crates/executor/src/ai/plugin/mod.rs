//! Format plugins (D1427–D1444): the pure halves of reading an answer through a plugin's
//! `format/read`. What the plugin is sent ([`params`]), what its answer means ([`answer`]),
//! which plugin reads a format ([`PluginFormats`]), and the placeholder format that stands for
//! a plugin's until the plugin has read the answer ([`Pending`]).

mod answer;
mod params;
mod pending;
mod registry;

pub use answer::answer;
pub use params::{METHOD, response, sent};
pub use pending::Pending;
pub use registry::{FormatPlugin, PluginFormats};
