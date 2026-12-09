//! The LSP framing `vc sdk serve` speaks on stdin and stdout, as the plugin protocol does: a
//! `Content-Length: <bytes>` header, a blank line, then the JSON body (D334). The plugin host's
//! framing, so the two cannot drift.

use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncWrite};

/// The largest message read: 16 MiB.
pub const MAX_FRAME: usize = vc_adapter_plugins::MAX_FRAME;

/// Reads the next message's body, unparsed: `None` once the stream ends between messages. A body
/// that is not JSON leaves the stream at the next message.
///
/// # Errors
///
/// Why the bytes are not a message: a header line over 1 KiB, a missing, non-numeric or
/// too-large `Content-Length`, a body over [`MAX_FRAME`], or a stream that ends inside one;
/// the stream is then no longer at a message.
pub async fn read_frame<R: AsyncBufRead + Unpin + Send>(reader: &mut R) -> Result<Option<Vec<u8>>, String> {
    vc_adapter_plugins::read_frame(reader).await
}

/// Writes `message` with its header.
///
/// # Errors
///
/// When the stream cannot be written, such as a reader that has gone.
pub async fn write_frame<W: AsyncWrite + Unpin + Send>(writer: &mut W, message: &Value) -> std::io::Result<()> {
    vc_adapter_plugins::write_frame(writer, message).await
}
