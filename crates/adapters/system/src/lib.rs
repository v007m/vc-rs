//! System adapter: discovery and files, clock, environment, commands, git and config sources.
//!
//! Without the default `host` feature only [`SystemClock`] and [`SteppingClock`] (capture mode's
//! clock, #187) are built: the docs playground
//! (`vc-browser`, D293) uses it in WebAssembly, where the rest has no host to run on.
#![cfg_attr(
    feature = "host",
    doc = r"
With `host` it finds the project ([`find_project_root`]), reads its definition files
([`FsSources`], a `SourceProvider`) and keeps the compile cache at
`.vibranium/cache/compile.bin` ([`FsCompileCache`], a `CompileCacheStore`) (D132, D133). It
gives a snapshot of the process environment ([`SystemEnvironment`], an `Environment`) and today's date in UTC
([`SystemClock`], a `Clock`). The config layers around the project's files are
[`UserConfig`] below them and [`DotEnv`], [`EnvVars`] and [`SetFlags`] above them, each a
`ConfigSource` (D129, D182). [`ProcessRunner`] runs a program with its arguments as a list,
never through a shell of its own (a `CommandRunner`), keeping the tail of each output stream
and ending the whole process group on a timeout; [`SystemHostProbe`] reads the process's CPU time and resident memory for a load run's Hosts
panel (a `HostProbe`, D676). [`SystemBrowser`] opens a sign-in
URL with `open` or `xdg-open` through it (a `Browser`). [`NotifyWatcher`] reports the
project files saved, in batches 200 ms apart, for `vc watch` (a `FileWatcher`, D180, D190).
[`UserData`] finds the per-user data folder and makes the Scratch Pad in it (D1681, D1682).
Nothing here reads or writes outside the project root but the user config and the Scratch Pad: links that lead
out of it are reported, not followed.
"
)]

/// Builds each item only with the `host` feature.
macro_rules! host {
    ($($item:item)*) => { $(#[cfg(feature = "host")] $item)* };
}

mod clock;
mod stepping_clock;

pub use clock::SystemClock;
pub use stepping_clock::SteppingClock;

host! {
    mod background;
    mod bin;
    mod browser;
    mod command;
    mod compile_cache;
    mod config_sources;
    mod confine;
    mod environment;
    mod git;
    mod git_pane;
    mod host;
    mod root;
    mod sources;
    mod user_config;
    mod user_data;
    mod watcher;
    mod windowless;

    pub use bin::Bin;
    pub use browser::{CodeSink, SystemBrowser};
    pub use command::ProcessRunner;
    pub use compile_cache::FsCompileCache;
    pub use config_sources::{DOT_ENV, DotEnv, EnvVars, SetFlags, old_names, read_vc_names, successor, unread_vc_names};
    pub use environment::SystemEnvironment;
    pub use git::GitVcs;
    pub use host::SystemHostProbe;
    pub use root::{CONFIG_FILE, find_project_root, has_yml_config, project_path};
    pub use sources::FsSources;
    pub use user_config::UserConfig;
    pub use user_data::{BUNDLE_ID, UserData};
    pub use watcher::NotifyWatcher;
}
