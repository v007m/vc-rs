//! The engine service's `WatchFiles` stream (D1601): each batch of saved definition files, as
//! `vc watch` sees them (`Engine::watch`: the config's `paths`, the root `.env` and
//! `.env.schema`, 200 ms after the last save of a burst), so the web UI reads the tree, the
//! check and an open file again. The engine's watch hands batches over a blocking channel; a
//! thread of the blocking pool forwards them and stops, ending the watch, within a poll of the
//! stream closing or the server shutting down. A server keeps at most four watches open; one
//! more is refused with `resource_exhausted` until one ends (D1818).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use tokio::sync::mpsc;
use vc_contracts::engine::v1 as wire;
use vc_engine::SourcePath;

use crate::engine_api::{EngineApi, Rpcs};
use crate::{Code, ConnectError, Sink};

/// How often the forwarding thread looks whether the stream is still open.
const POLL: Duration = Duration::from_millis(250);
/// Batches that wait for a slow client.
const BATCHES: usize = 16;

/// Serves `WatchFiles`.
pub fn register(rpcs: Rpcs) -> Rpcs {
    rpcs.server_stream("WatchFiles", watch_files)
}

/// Streams each batch of changed paths to `sink` until it closes or the server stops.
async fn watch_files(
    api: Arc<EngineApi>,
    _: wire::WatchFilesRequest,
    sink: Sink<wire::WatchFilesResponse>,
) -> Result<(), ConnectError> {
    let Some(_slot) = api.watchers().take().await else {
        return Err(ConnectError::new(Code::ResourceExhausted, "four file watches are open, the most a server keeps"));
    };
    let saved = api.blocking(vc_engine::Engine::watch).await?;
    let (sender, mut batches) = mpsc::channel(BATCHES);
    drop(tokio::task::spawn_blocking(move || forward(&saved, &sender)));
    loop {
        tokio::select! {
            batch = batches.recv() => {
                let Some(paths) = batch else { return Ok(()) };
                sink.send(&wire::WatchFilesResponse { paths }).await?;
            }
            () = sink.closed() => return Ok(()),
        }
    }
}

/// Hands each of `saved`'s batches to `sender` as paths, until either side has gone.
fn forward(saved: &Receiver<Vec<SourcePath>>, sender: &mpsc::Sender<Vec<String>>) {
    while !sender.is_closed() {
        match saved.recv_timeout(POLL) {
            Ok(batch) => {
                let paths = batch.iter().map(|path| path.as_str().to_owned()).collect();
                if sender.blocking_send(paths).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
#[path = "watch_rpcs_tests.rs"]
mod tests;
