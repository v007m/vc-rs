//! A test's `summary` (D1153, D1318): the run-level reducers over its instances' samples. The
//! reduction is pure: `reduce` turns a `SummaryJob` into a `SummaryResult`. Each instance's
//! shell collects its samples, the run machine's `SummaryBook` says when a test is complete, and
//! the run shell reduces it.

mod book;
mod columns;
mod gate;
mod grouping;
mod job;
mod metrics;
mod overall;
mod parts;
mod reduce;
mod reducers;
mod samples;
mod shape;
mod stats;
mod table;

pub use book::{SummaryBook, sampled};
pub use columns::ReduceCx;
pub use job::{CallSample, InstanceEnd, InstanceSamples, LabelSample, Sampled, Slot, SummaryJob, TestRuns};
pub use reduce::reduce;
pub use samples::Collector;
pub use stats::nearest_ranks;
