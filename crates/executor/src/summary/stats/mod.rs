//! The statistics of a summary (D1302–D1313), in house and deterministic: no randomness, and
//! sums in a fixed order, so the same samples give the same bits.

mod agreement;
mod categories;
mod groups;
mod interval;
mod paired;
mod pass_k;
mod percentile;
mod quantile;
mod rows;

pub use agreement::{Labelled, kappa, tnr, tpr};
pub use categories::{Unit, distance, entropy, shares};
pub use groups::{Group, gap, groups};
pub use interval::Estimate;
pub use paired::{Pair, paired};
pub use pass_k::{pass_all, pass_any};
pub use percentile::{nearest_rank, nearest_ranks, total};
pub use rows::{RowValue, Spread};
