//! Scorer plugins (E9, D1402–D1411): a plugin score settles after the call's other checks, as a
//! model score does. [`entry`] reads a call's plugin entries while its render is at hand,
//! [`request`] turns an entry's `of` and keys into `scorer/score` params, [`media`] an image or
//! audio `of` into what the plugin is sent, and [`answer`] the plugin's answer into a
//! [`super::Scored`]; [`drive`] asks the plugins in between, and [`registry`] finds each
//! scorer's plugin.

mod answer;
mod drive;
mod entry;
mod media;
mod recall;
mod registry;
mod request;

pub use answer::{Answerer, scored};
pub use drive::Asker;
pub use entry::{Entry, entries};
pub use registry::{PluginScorers, ScorerPlugin};
