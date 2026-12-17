//! Model scorers (E6, D1232): `judge` and `embedding` each split into a pure [`ModelScorer::ask`],
//! which turns the rendered inputs into the `prompt` root's values, and a pure
//! [`ModelScorer::read`], which turns the answers into a [`super::Scored`]. The async driver
//! between them sends the calls through the pipeline.

mod embedding;
mod judge;
mod registry;
mod scorer;

pub use registry::ModelScorers;
pub use scorer::{Asks, ModelInput, ModelScorer};
