//! Plugins: on disk, and running.
//!
//! `vc plugin add` fetches one from a `path:` folder or an `npm:` package into a staging folder,
//! and once its permissions are approved it moves to `.vibranium/plugins/<id>/`.
//! [`FsPluginStore`] is the `vc_interfaces::PluginStore` the engine uses. A folder's integrity is
//! a BLAKE3 hash over its files; an npm package's is the one npm reports. Programs (`npm`, `tar`)
//! run with their arguments as a list, never through a shell.
//!
//! A run talks to each plugin it uses through a [`StdioPluginHost`], the
//! `vc_interfaces::PluginHost` that starts the plugin's process on first use and speaks JSON-RPC
//! 2.0 to it over stdin and stdout, each message framed by a `Content-Length` header as in LSP
//! (`docs/design/plugin-protocol.md`). A confined host holds the plugin's process to its
//! manifest's permissions where the OS can: Landlock on Linux, through `vc` run again as the
//! launcher ([`launch`]), and Seatbelt on macOS.

mod answer;
mod confine;
#[cfg(target_os = "linux")]
mod confine_linux;
#[cfg(target_os = "macos")]
mod confine_macos;
mod executor;
mod folder;
mod found;
mod host;
mod npm;
mod owned;
mod passed;
mod rpc;
mod session;
mod stderr_log;
mod store;
mod windowless;

pub use confine::{Confiner, LAUNCHER_ARG, launch};
pub use executor::{PluginTransport, SEND_METHOD};
pub use found::{entry_found, entry_found_on};
pub use host::{DATA_ENV, PROTOCOL_VERSION, StdioPluginHost};
pub use stderr_log::{LOG_LIMIT, STDERR_LOG};
pub use store::FsPluginStore;
