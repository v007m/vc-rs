//! Prints a docs frame of the TUI as truecolor ANSI, the same on every take (#113, D1576), for
//! `site/scripts/screenshots/terminals.mjs` to draw in its terminal:
//!
//! `cargo run -q -p vc-tui --example frames -- <run|load>`

#[path = "../tests/support/frames.rs"]
mod frames;

use std::error::Error;

/// How to run it.
const USAGE: &str = "usage: frames <run|load>";

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let which = std::env::args().nth(1).unwrap_or_default();
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let buffer = match which.as_str() {
        "run" => runtime.block_on(frames::run())?,
        "load" => frames::load()?,
        _ => return Err(USAGE.into()),
    };
    print!("{}", frames::ansi(&buffer));
    Ok(())
}
