//! Programs started in the background (D1149): a watcher task owns each one, publishes what it
//! writes over a `watch` channel and takes stop requests over an `mpsc` channel, so nothing is
//! locked.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::ExitStatus;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::net::TcpStream;
use tokio::process::Child;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use vc_interfaces::{CommandError, CommandOutput, CommandSpec, RunningProcess};

use crate::command::{command, not_run};

/// How long a connection to a port may take before it counts as nobody listening.
const CONNECT: Duration = Duration::from_millis(250);
/// How long the streams are still read once the program has exited, as a foreground run does.
const DRAIN: Duration = Duration::from_millis(200);
/// How much is read from a stream at a time.
const CHUNK: usize = 8 * 1024;

/// Starts `spec` with its own watcher; the handle stops it, and kills it when dropped.
pub fn spawn(spec: &CommandSpec) -> Result<Arc<dyn RunningProcess>, CommandError> {
    let confined = crate::confine::inside(spec)?;
    let mut child = command(spec, confined.as_deref()).spawn().map_err(|error| not_run(spec, &error))?;
    let tree = Tree { leader: child.id() };
    let (seen, view) = watch::channel(Seen { output: CommandOutput::default(), running: true });
    let pumps = tokio::spawn(pump((child.stdout.take(), child.stderr.take()), seen.clone(), spec.output_cap));
    let (stops, requests) = mpsc::channel(1);
    let watcher = Watcher { child, seen, pumps, tree };
    drop(tokio::spawn(watcher.watch(requests)));
    Ok(Arc::new(Background { program: spec.program.clone(), seen: view, stops, tree }))
}

/// What a background program has written, and whether it still runs.
#[derive(Clone)]
struct Seen {
    output: CommandOutput,
    running: bool,
}

/// A request to stop the program: the grace before the kill, and where the output goes.
struct Stop {
    grace: Duration,
    reply: oneshot::Sender<CommandOutput>,
}

/// The handle the executor holds. Dropped while the program runs, it kills its tree at once, so
/// even an exit that runs no more tasks leaves nothing behind.
struct Background {
    program: String,
    seen: watch::Receiver<Seen>,
    stops: mpsc::Sender<Stop>,
    tree: Tree,
}

impl fmt::Debug for Background {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Background").field("program", &self.program).field("running", &self.running()).finish_non_exhaustive()
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        if self.running() {
            self.tree.kill();
        }
    }
}

#[async_trait]
impl RunningProcess for Background {
    fn so_far(&self) -> CommandOutput {
        self.seen.borrow().output.clone()
    }

    fn running(&self) -> bool {
        self.seen.borrow().running
    }

    async fn listening(&self, port: u16) -> bool {
        let hosts = [SocketAddr::from((Ipv4Addr::LOCALHOST, port)), SocketAddr::from((Ipv6Addr::LOCALHOST, port))];
        for host in hosts {
            if tokio::time::timeout(CONNECT, TcpStream::connect(host)).await.is_ok_and(|connected| connected.is_ok()) {
                return true;
            }
        }
        false
    }

    async fn stop(&self, grace: Duration) -> Result<CommandOutput, CommandError> {
        let gone = || CommandError::Failed { program: self.program.clone(), reason: "its watcher is gone".to_owned() };
        let (reply, output) = oneshot::channel();
        self.stops.send(Stop { grace, reply }).await.map_err(|_| gone())?;
        output.await.map_err(|_| gone())
    }
}

/// The task that owns the child: it waits for it to exit or for a stop, whichever comes first.
struct Watcher {
    child: Child,
    seen: watch::Sender<Seen>,
    pumps: JoinHandle<()>,
    tree: Tree,
}

impl Watcher {
    /// Runs until a stop is answered or the handle is dropped, then leaves no process behind.
    async fn watch(mut self, mut requests: mpsc::Receiver<Stop>) {
        let request = tokio::select! {
            status = self.child.wait() => {
                self.ended(status.ok()).await;
                self.tree.kill();
                requests.recv().await
            }
            request = requests.recv() => request,
        };
        let grace = request.as_ref().map_or(Duration::ZERO, |stop| stop.grace);
        self.stop(grace).await;
        if let Some(stop) = request {
            stop.reply.send(self.seen.borrow().output.clone()).ok();
        }
    }

    /// Asks the tree to end, kills it after `grace`, then kills what is left of it.
    async fn stop(&mut self, grace: Duration) {
        if self.seen.borrow().running {
            self.tree.terminate();
            let status = if let Ok(status) = tokio::time::timeout(grace, self.child.wait()).await {
                status
            } else {
                self.tree.kill();
                self.child.wait().await
            };
            self.ended(status.ok()).await;
        }
        self.tree.kill();
    }

    /// Marks the program ended with `status`, once its streams are read to their end or [`DRAIN`]
    /// has passed, so its last words are kept.
    async fn ended(&mut self, status: Option<ExitStatus>) {
        tokio::time::timeout(DRAIN, &mut self.pumps).await.ok();
        self.seen.send_modify(|seen| {
            seen.running = false;
            seen.output.status = status.and_then(|status| status.code());
        });
    }
}

/// Reads both streams into `seen` as they come, keeping the last `cap` bytes of each.
async fn pump(
    (stdout, stderr): (Option<impl AsyncRead + Unpin>, Option<impl AsyncRead + Unpin>),
    seen: watch::Sender<Seen>,
    cap: usize,
) {
    let out = read(stdout, |chunk| seen.send_modify(|seen| keep(&mut seen.output, cap, (chunk, &[]))));
    let err = read(stderr, |chunk| seen.send_modify(|seen| keep(&mut seen.output, cap, (&[], chunk))));
    tokio::join!(out, err);
}

/// Hands each chunk `stream` gives to `kept`, to its end or its first error.
async fn read(stream: Option<impl AsyncRead + Unpin>, kept: impl Fn(&[u8])) {
    let Some(mut stream) = stream else { return };
    let mut chunk = vec![0; CHUNK];
    while let Ok(read @ 1..) = stream.read(&mut chunk).await {
        kept(chunk.get(..read).unwrap_or_default());
    }
}

/// `output` with `stdout` and `stderr` added, each stream cut to its last `cap` bytes.
fn keep(output: &mut CommandOutput, cap: usize, (stdout, stderr): (&[u8], &[u8])) {
    output.stdout.extend_from_slice(stdout);
    output.stderr.extend_from_slice(stderr);
    let whole = std::mem::take(output);
    *output = whole.capped(cap);
}

/// The process tree a background program leads: its process group on unix, the tree `taskkill`
/// walks on Windows.
#[derive(Clone, Copy)]
struct Tree {
    leader: Option<u32>,
}

impl Tree {
    /// Asks every process in it to end: `SIGTERM` to the group. Windows has no such request, so
    /// the tree is killed.
    fn terminate(self) {
        #[cfg(unix)]
        self.signal(rustix::process::Signal::TERM);
        #[cfg(windows)]
        self.kill();
    }

    /// Kills every process in it.
    fn kill(self) {
        #[cfg(unix)]
        self.signal(rustix::process::Signal::KILL);
        #[cfg(windows)]
        self.taskkill();
    }

    /// `taskkill /T /F`: the leader and every process it started, killed.
    #[cfg(windows)]
    fn taskkill(self) {
        if let Some(leader) = self.leader {
            let mut taskkill = std::process::Command::new("taskkill");
            taskkill.args(["/T", "/F", "/PID", &leader.to_string()]);
            taskkill.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null());
            crate::windowless::windowless(taskkill.stderr(std::process::Stdio::null())).status().ok();
        }
    }

    #[cfg(unix)]
    fn signal(self, signal: rustix::process::Signal) {
        use rustix::process::{Pid, kill_process_group};
        if let Some(pid) = self.leader.and_then(|leader| i32::try_from(leader).ok()).and_then(Pid::from_raw) {
            kill_process_group(pid, signal).ok();
        }
    }
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
