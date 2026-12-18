//! Model scorers (E6, D1232): `judge` and `embedding` each split into a pure [`ModelScorer::ask`],
//! which turns the rendered inputs into the `prompt` root's values, and a pure
//! [`ModelScorer::read`], which turns the answers into a [`super::Scored`]. The async driver
//! between them, [`Pending::drive`], sends the calls through the pipeline.

mod budget;
mod drive;
mod embedding;
mod judge;
mod pending;
mod recall;
mod registry;
mod scorer;
mod scoring;
pub(in crate::score) mod settle;

pub use budget::{Booking, Budget};
pub(in crate::score) use drive::{Judged, over_budget, spent};
pub(in crate::score) use judge::cut;
pub use pending::Pending;
pub use recall::versioned_key;
pub(in crate::score) use recall::{recalled, remember};
pub use registry::ModelScorers;
pub use scorer::{Asks, ModelInput, ModelScorer};
pub use scoring::ModelScoring;
