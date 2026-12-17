//! A test's `summary` (D1153, D1318): the run-level reducers over its instances' samples. The
//! reduction is pure: `reduce` turns a `SummaryJob` into a `SummaryResult`.

mod columns;
mod gate;
mod job;
mod metrics;
mod overall;
mod parts;
mod reduce;
mod reducers;
mod shape;
mod stats;
mod table;
