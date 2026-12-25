//! Capture mode (#187): `VC_CAPTURE`, read where `vc` builds a project's engine and where it
//! starts the demo, and nowhere else. It is for the docs pictures, so it has no flag.

use vc_engine::Capture;

/// The variable that turns capture mode on: `1`, or the Unix time in milliseconds its clock
/// starts at.
pub const VARIABLE: &str = "VC_CAPTURE";

/// Capture mode, when the environment turns it on.
pub fn from_env() -> Option<Capture> {
    Capture::from_setting(std::env::var(VARIABLE).ok().as_deref())
}
