//! This user's private folder for the demo's pidfiles and joins (`vc demo`): the pidfile `stop`
//! reads, and one file per `start` that joined a demo another one launched.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

/// How many joins one caller can hold on a demo at once.
const JOINS: u32 = 64;

/// How long a join counts after its caller is gone: the caller may be a shell that ran `start`
/// and ended, while the run around it still uses the demo.
const JOINED: Duration = Duration::from_hours(1);

/// The pidfile of the demo on `port`, in this user's [`folder`] so `stop` finds it from any
/// folder; `None` when that folder is not this user's own.
pub fn pidfile(port: u16) -> Option<PathBuf> {
    folder().map(|folder| folder.join(format!("{port}.pid")))
}

/// The ports of the demos this user started with `--detach` and has not stopped, sorted: the
/// pidfiles in the [`folder`] whose process still runs (a dead one's file is left for `stop` on
/// its port to remove; where a pid cannot be checked, every pidfile counts).
pub fn recorded() -> Vec<u16> {
    let Some(entries) = folder().and_then(|folder| fs::read_dir(folder).ok()) else { return Vec::new() };
    let port = |name: String| name.strip_suffix(".pid")?.parse().ok();
    let mut ports: Vec<u16> = entries
        .flatten()
        .filter(|entry| running(&entry.path()))
        .filter_map(|entry| port(entry.file_name().to_string_lossy().into_owned()))
        .collect();
    ports.sort_unstable();
    ports
}

/// Whether the process the pidfile at `path` names still runs.
#[cfg(unix)]
fn running(path: &Path) -> bool {
    let pid = fs::read_to_string(path).ok().and_then(|text| text.trim().parse().ok());
    pid.is_some_and(alive)
}

/// Where a pid cannot be checked, the pidfile counts.
#[cfg(not(unix))]
const fn running(_path: &Path) -> bool {
    true
}

/// How long a `start` waits for its turn while another `start` on the port launches its demo:
/// that one gives it up within its wait for the demo to answer.
const TURN: Duration = Duration::from_secs(15);

const POLL: Duration = Duration::from_millis(50);

/// Waits for this `start`'s turn on `port`, so two `start`s at once take turns: the second finds
/// the first's demo answering and joins it, instead of seeing the port taken before the demo
/// answers. The turn is an OS lock on `<port>.lock` (D297), held until the file is dropped and freed
/// when `vc` exits, so a crash leaves none behind; the empty file stays for the next `start`. The
/// file is checked as the folder is, on the handle opened: this user's own, not a link
/// ([`opened_here`]). `None` (no turn, as before) when there is nowhere private for it, or another
/// `start` holds it past [`TURN`].
pub fn turn(port: u16) -> Option<fs::File> {
    let path = folder()?.join(format!("{port}.lock"));
    let mut options = fs::OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&path).ok()?;
    if !opened_here(&file, &path) {
        return None;
    }
    let deadline = Instant::now() + TURN;
    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => thread::sleep(POLL),
            Err(_) => return None,
        }
    }
}

/// The folder with one file per `start` that joined the demo on `port`, named `<pid>.<n>` for
/// the process that called it: each still uses the demo while that process lives, and for
/// [`JOINED`] after it joined.
pub fn users(port: u16) -> Option<PathBuf> {
    folder().map(|folder| folder.join(format!("{port}.users")))
}

/// This user's folder for the demo's pidfiles and joins, made private to the user. The temp
/// folder may be shared, so it is named for the user and refused unless it is the user's own
/// folder, not a link.
fn folder() -> Option<PathBuf> {
    let folder = env::temp_dir().join(folder_name());
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&folder).ok()?;
    own_folder(&folder).then_some(folder)
}

#[cfg(unix)]
pub fn folder_name() -> String {
    format!("vibranium-demo-{}", rustix::process::getuid().as_raw())
}

#[cfg(not(unix))]
pub fn folder_name() -> String {
    "vibranium-demo".into()
}

/// Notes that this `start` uses a demo another one launched; when it cannot, the next `stop`
/// ends the demo as before.
pub fn join(port: u16) {
    let Some(folder) = users(port) else { return };
    if !fs::create_dir_all(&folder).is_ok_and(|()| own_folder(&folder)) {
        return;
    }
    let caller = caller();
    for n in 0..JOINS {
        if fs::File::create_new(folder.join(format!("{caller}.{n}"))).is_ok() {
            break;
        }
    }
}

/// Takes one joined `start` that still [`counts`] off the demo on `port`, and drops those that
/// no longer do (the caller crashed before its `stop`); whether one was taken, so the demo keeps
/// running.
pub fn left_to_another(port: u16) -> bool {
    let Some(folder) = users(port).filter(|folder| own_folder(folder)) else { return false };
    let Ok(entries) = fs::read_dir(&folder) else { return false };
    let mut taken = false;
    for entry in entries.flatten() {
        let Some(pid) = joined_by(&entry.file_name().to_string_lossy()) else { continue };
        let live = counts(&entry, pid);
        if !taken || !live {
            let removed = fs::remove_file(entry.path()).is_ok();
            taken |= removed && live;
        }
    }
    taken
}

/// Whether a join still keeps the demo up: its caller runs, or it joined less than [`JOINED`]
/// ago.
fn counts(entry: &fs::DirEntry, pid: u32) -> bool {
    let age = entry.metadata().and_then(|metadata| metadata.modified()).ok().and_then(|made| made.elapsed().ok());
    age.is_some_and(|age| age < JOINED) || alive(pid)
}

/// The pid a joined file `<pid>.<n>` names.
fn joined_by(name: &str) -> Option<u32> {
    name.split_once('.').and_then(|(pid, _)| pid.parse().ok())
}

/// The process that called this `start`, which outlives it: the run whose `command:` it is (a
/// one-command shell line runs it in the shell's place), or the user's shell. A longer shell
/// line ends before the run does, so a join also counts for [`JOINED`].
#[cfg(unix)]
fn caller() -> u32 {
    u32::try_from(rustix::process::Pid::as_raw(rustix::process::getppid())).unwrap_or_else(|_| process::id())
}

#[cfg(not(unix))]
fn caller() -> u32 {
    process::id()
}

/// Whether the process `pid` still runs; one of another user's counts.
#[cfg(unix)]
fn alive(pid: u32) -> bool {
    let Some(pid) = i32::try_from(pid).ok().and_then(rustix::process::Pid::from_raw) else { return false };
    matches!(rustix::process::test_kill_process(pid), Ok(()) | Err(rustix::io::Errno::PERM))
}

/// Elsewhere a join counts until its `stop`, or for [`JOINED`].
#[cfg(not(unix))]
const fn alive(_pid: u32) -> bool {
    false
}

/// Whether `file`, opened at `path`, is the regular file this user owns there and not one a link
/// led to: the path, read without following a link, is the same file (device and inode) as the
/// handle, so a link swapped in or out around the open is refused.
#[cfg(unix)]
fn opened_here(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(opened), Some(there)) = (file.metadata(), own(path)) else { return false };
    there.is_file() && (opened.dev(), opened.ino()) == (there.dev(), there.ino())
}

/// Elsewhere the path is checked without following a link, as a folder is.
#[cfg(not(unix))]
fn opened_here(_file: &fs::File, path: &Path) -> bool {
    own(path).is_some_and(|metadata| metadata.is_file())
}

/// Whether `path` is a folder this user owns, not a link.
fn own_folder(path: &Path) -> bool {
    own(path).is_some_and(|metadata| metadata.is_dir())
}

/// What `path` is when this user owns it, read without following a link (a link is neither a
/// folder nor a file): the temp folder may be shared, and another user's link there is never
/// followed.
fn own(path: &Path) -> Option<fs::Metadata> {
    let metadata = fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    let mine = std::os::unix::fs::MetadataExt::uid(&metadata) == rustix::process::getuid().as_raw();
    #[cfg(not(unix))]
    let mine = true;
    mine.then_some(metadata)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;

    #[cfg(unix)]
    use super::opened_here;
    use super::{folder, pidfile, recorded, turn};

    /// A port the OS just handed out, so no demo answers on it and no other test run names its
    /// files in this user's real folder.
    fn free_port() -> u16 {
        TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
    }

    #[test]
    fn a_turn_is_held_until_it_is_dropped() {
        let port = free_port();
        let held = turn(port).unwrap();
        let lock = folder().unwrap().join(format!("{port}.lock"));
        let other = fs::File::open(&lock).unwrap();
        assert!(matches!(other.try_lock(), Err(fs::TryLockError::WouldBlock)), "another start waits");
        drop(held);
        assert!(other.try_lock().is_ok(), "the next start gets its turn");
        fs::remove_file(&lock).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_file_that_is_a_link_gives_no_turn() {
        let elsewhere = tempfile::tempdir().unwrap();
        let port = free_port();
        let link = folder().unwrap().join(format!("{port}.lock"));
        fs::remove_file(&link).ok();
        std::os::unix::fs::symlink(elsewhere.path().join("planted"), &link).unwrap();
        let given = turn(port);
        fs::remove_file(&link).unwrap();
        assert!(given.is_none(), "a link is never locked through");
    }

    #[cfg(unix)]
    #[test]
    fn a_handle_to_another_file_than_the_path_names_is_not_the_lock_file() {
        let files = tempfile::tempdir().unwrap();
        let (here, there) = (files.path().join("here"), files.path().join("there"));
        fs::write(&here, "").unwrap();
        fs::write(&there, "").unwrap();
        assert!(opened_here(&fs::File::open(&here).unwrap(), &here), "the file the path names");
        assert!(!opened_here(&fs::File::open(&there).unwrap(), &here), "a file swapped in around the open");
    }

    #[cfg(unix)]
    #[test]
    fn a_pidfile_of_a_dead_process_is_not_counted() {
        let (dead, live) = (free_port(), free_port());
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        let (stale, running) = (pidfile(dead).unwrap(), pidfile(live).unwrap());
        fs::write(&stale, pid.to_string()).unwrap();
        fs::write(&running, std::process::id().to_string()).unwrap();
        let ports = recorded();
        fs::remove_file(&stale).unwrap();
        fs::remove_file(&running).unwrap();
        assert!(!ports.contains(&dead), "a dead pid is no demo: {ports:?}");
        assert!(ports.contains(&live), "a live one is: {ports:?}");
    }
}
