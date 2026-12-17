//! Checks: a call's merged `expect`, evaluated against its response (syntax reference "Checks
//! and matchers"). Every matcher is an entry in the [`MatcherRegistry`].

mod compare;
mod compose;
mod errors;
mod evaluate;
mod literal;
mod messages;
mod registry;
mod schema;
mod shape;
mod text;

pub use errors::normalised;
pub use evaluate::{Subject, diff, evaluate, verdict};
pub use evaluate::{reported_code, score_verdict};
pub use literal::LiteralArgs;
pub use registry::{Arguments, Judge, MatcherFn, MatcherRegistry};
pub use schema::Schemas;

#[cfg(test)]
#[path = "score_check_tests.rs"]
mod score_tests;
#[cfg(test)]
mod testing;
#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
