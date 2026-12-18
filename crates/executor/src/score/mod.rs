//! `expect.scores` (D1151, D1192): each scorer is a [`Scorer`] in the [`Scorers`] registry, which
//! the [`crate::MatcherRegistry`] carries; [`scored`] renders an entry and turns what its scorer
//! gives into a [`vc_model::Score`].

mod apply;
mod args;
mod bleu;
mod calls;
mod choice;
mod constraints;
mod instructions;
mod leak;
mod matching;
mod model;
mod numeric;
#[cfg_attr(not(test), expect(dead_code, reason = "the plugin score driver uses it from the next PR (#180 PR 7)"))]
mod plugin;
mod read;
mod refusal;
mod registry;
mod scorer;
mod similarity;
#[cfg(test)]
mod testing;
mod text;
mod tool_calls;
mod trajectory;

pub use apply::scored;
use apply::settled;
pub use model::{Asks, Booking, Budget, ModelInput, ModelScorer, ModelScorers, ModelScoring, Pending};
pub use registry::Scorers;
pub use scorer::{ScoreInput, Scored, Scorer};
