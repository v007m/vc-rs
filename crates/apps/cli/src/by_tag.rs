//! `vc run --by-tag <ns>` and `vc report --by-tag <ns>`: the run's instances per tag, after the
//! totals or the files (D1452, D1490, D1498).

use std::io::Write;

use vc_engine::TagRollup;

use crate::stdout;

/// Prints each rollup: a header, then one line per tag. Display only.
pub fn print(rollups: &[TagRollup]) {
    let mut out = stdout::out();
    for rollup in rollups {
        let _ = writeln!(out, "{}", rollup.lines().join("\n"));
    }
}
