//! The LSP framing of each JSON-RPC message on stdio: a `Content-Length: <bytes>` header, a
//! blank line, then the JSON body. Plugins speak it to the host and an SDK to `vc sdk serve`
//! (D334); both take it from here, so the two cannot drift (D1047).
//!
//! The grammar read: each header line ends at a LF, with or without a CR before it, and the
//! headers end at the first line that is empty once its trailing whitespace is trimmed. A line
//! is at most 1 KiB and the headers at most 8 KiB in all, the blank line included. A header
//! other than `Content-Length` (in any case) is skipped, and the last `Content-Length` counts;
//! its value, trimmed, is ASCII digits only (no sign). The body is exactly that many bytes. Writes always end lines in CRLF.

use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

/// The largest message read: 16 MiB.
pub const MAX_FRAME: usize = 16 * 1024 * 1024;

/// The longest header line read, end of line included; a longer one is refused unread.
const MAX_HEADER: usize = 1024;

/// The most header bytes one message may have in all, the blank line included.
const MAX_HEADER_BLOCK: usize = 8 * 1024;

/// Reads the next message: `None` once the stream ends between messages.
///
/// # Errors
///
/// Why the bytes are not a message: those of [`read_frame`], or a body that is not JSON.
pub async fn read_json_frame<R: AsyncBufRead + Unpin + Send>(reader: &mut R) -> Result<Option<Value>, String> {
    let Some(body) = read_frame(reader).await? else { return Ok(None) };
    serde_json::from_slice(&body).map(Some).map_err(|error| format!("a message is not JSON: {error}"))
}

/// Reads the next message's body, unparsed, so a body that is not JSON leaves the stream at
/// the next message: `None` once the stream ends between messages.
///
/// # Errors
///
/// Why the bytes are not a message: a header line over 1 KiB, a missing or bad
/// `Content-Length`, a body over [`MAX_FRAME`], or a stream that ends inside one. After an
/// error the stream is no longer at a message.
pub async fn read_frame<R: AsyncBufRead + Unpin + Send>(reader: &mut R) -> Result<Option<Vec<u8>>, String> {
    let Some(length) = content_length(reader).await? else { return Ok(None) };
    if length > MAX_FRAME {
        return Err(format!("a message of {length} bytes is over the {MAX_FRAME}-byte limit"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.map_err(|error| format!("the stream ended inside a message: {error}"))?;
    Ok(Some(body))
}

/// Writes `message` with its header.
///
/// # Errors
///
/// When the stream cannot be written, such as a reader that has gone.
pub async fn write_frame<W: AsyncWrite + Unpin + Send>(writer: &mut W, message: &Value) -> std::io::Result<()> {
    let body = message.to_string();
    writer.write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).await?;
    writer.flush().await
}

/// The headers up to the blank line, at most [`MAX_HEADER_BLOCK`] bytes: the `Content-Length`
/// they give, `None` when the stream ends before the first header byte.
async fn content_length<R: AsyncBufRead + Unpin + Send>(reader: &mut R) -> Result<Option<usize>, String> {
    let mut length = None;
    let mut read = 0;
    loop {
        let Some(line) = header_line(reader, read == 0).await? else { return Ok(None) };
        read += line.len();
        if read > MAX_HEADER_BLOCK {
            return Err(format!("a message's headers are over {MAX_HEADER_BLOCK} bytes"));
        }
        let header = line.trim_end();
        if header.is_empty() {
            return length.map(Some).ok_or_else(|| "a message has no Content-Length".to_owned());
        }
        length = header_length(header)?.or(length);
    }
}

/// One header line, end of line included, read no further than [`MAX_HEADER`] bytes; `None`
/// when the stream ends before it and `first` says no header byte came before it.
async fn header_line<R: AsyncBufRead + Unpin + Send>(reader: &mut R, first: bool) -> Result<Option<String>, String> {
    let mut line = Vec::new();
    let limited = (&mut *reader).take(MAX_HEADER as u64).read_until(b'\n', &mut line).await;
    let read = limited.map_err(|error| format!("cannot read a header: {error}"))?;
    if read == 0 && first {
        return Ok(None);
    }
    if line.ends_with(b"\n") {
        return String::from_utf8(line).map(Some).map_err(|_| "a header line is not UTF-8".to_owned());
    }
    if read == MAX_HEADER {
        return Err(format!("a header line is over {MAX_HEADER} bytes"));
    }
    Err("the stream ended inside the headers".to_owned())
}

fn header_length(header: &str) -> Result<Option<usize>, String> {
    match header.split_once(':') {
        Some((name, value)) if name.trim().eq_ignore_ascii_case("content-length") => {
            let value = value.trim();
            let length = value.bytes().all(|byte| byte.is_ascii_digit()).then(|| value.parse().ok()).flatten();
            length.map(Some).ok_or_else(|| format!("`{value}` is not a Content-Length"))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{MAX_FRAME, read_frame, read_json_frame as read, write_frame as write};

    #[tokio::test]
    async fn a_written_message_reads_back_and_the_end_is_none() {
        let mut bytes = Vec::new();
        write(&mut bytes, &json!({"id": 1, "result": "é"})).await.unwrap();
        write(&mut bytes, &json!([1, 2])).await.unwrap();
        assert!(bytes.starts_with(b"Content-Length: 22\r\n\r\n{"), "{}", String::from_utf8_lossy(&bytes));
        let mut reader = bytes.as_slice();
        assert_eq!(read(&mut reader).await, Ok(Some(json!({"id": 1, "result": "é"}))));
        assert_eq!(read(&mut reader).await, Ok(Some(json!([1, 2]))));
        assert_eq!(read(&mut reader).await, Ok(None));
    }

    #[tokio::test]
    async fn other_headers_are_skipped_and_case_does_not_matter() {
        let mut reader: &[u8] = b"content-type: application/json\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(read(&mut reader).await, Ok(Some(json!({}))));
    }

    #[tokio::test]
    async fn a_line_may_end_in_lf_alone_and_the_headers_end_at_the_first_empty_line() {
        let mut reader: &[u8] = b"Content-Length: 2\n\n{}Content-Length: 3\nX: 1\r\n\n[1]";
        assert_eq!(read(&mut reader).await, Ok(Some(json!({}))));
        assert_eq!(read(&mut reader).await, Ok(Some(json!([1]))));
        assert_eq!(read(&mut reader).await, Ok(None));
    }

    #[tokio::test]
    async fn the_headers_of_a_message_are_at_most_8_kib_in_all() {
        let block = |last: usize| {
            let padding = format!("X: {}\r\n", "a".repeat(995)).repeat(8) + &format!("X: {}\r\n", "a".repeat(last));
            format!("{padding}Content-Length: 2\r\n\r\n{{}}").into_bytes()
        };
        assert_eq!(read(&mut block(166).as_slice()).await, Ok(Some(json!({}))), "8192 bytes of headers are read");
        let over = read(&mut block(167).as_slice()).await;
        assert_eq!(over, Err("a message's headers are over 8192 bytes".to_owned()));
    }

    #[tokio::test]
    async fn broken_frames_say_what_is_wrong() {
        let cases: [(&[u8], &str); 7] = [
            (b"X: 1\r\n\r\n{}", "a message has no Content-Length"),
            (b"Content-Length: two\r\n\r\n", "`two` is not a Content-Length"),
            (b"Content-Length: +2\r\n\r\n{}", "`+2` is not a Content-Length"),
            (b"Content-Length: \r\n\r\n{}", "`` is not a Content-Length"),
            (b"Content-Length: 2\r\n", "the stream ended inside the headers"),
            (b"Content-Length: 5\r\n\r\n{}", "the stream ended inside a message"),
            (b"Content-Length: 3\r\n\r\nnot", "a message is not JSON"),
        ];
        for (mut reader, error) in cases {
            let read = read(&mut reader).await.unwrap_err();
            assert!(read.starts_with(error), "{read}");
        }
        let huge = format!("Content-Length: {}\r\n\r\n", MAX_FRAME + 1);
        assert!(read(&mut huge.as_bytes()).await.unwrap_err().contains("over the"));
        let overflow = format!("Content-Length: 1{}\r\n\r\n", "0".repeat(40));
        assert!(read(&mut overflow.as_bytes()).await.unwrap_err().contains("is not a Content-Length"));
        let negative: &[u8] = b"Content-Length: -1\r\n\r\n";
        assert!(read(&mut { negative }).await.unwrap_err().contains("is not a Content-Length"));
    }

    #[tokio::test]
    async fn a_header_line_over_the_limit_is_refused_unread() {
        let endless = format!("X-Pad: {}", "a".repeat(64 * 1024));
        let refused = read(&mut endless.as_bytes()).await.unwrap_err();
        assert_eq!(refused, "a header line is over 1024 bytes");
        let long = format!("X-Pad: {}\r\nContent-Length: 2\r\n\r\n{{}}", "a".repeat(1000));
        assert_eq!(read(&mut long.as_bytes()).await, Ok(Some(json!({}))), "a long line under the limit is read");
    }

    #[tokio::test]
    async fn a_header_line_cut_inside_a_character_is_too_long_not_garbled() {
        let line = format!("X-Pad: {}é\r\nContent-Length: 2\r\n\r\n{{}}", "a".repeat(1016));
        assert_eq!(read(&mut line.as_bytes()).await, Err("a header line is over 1024 bytes".to_owned()));
        let mut latin: &[u8] = b"X-Pad: \xe9\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(read(&mut latin).await, Err("a header line is not UTF-8".to_owned()));
    }

    #[tokio::test]
    async fn the_stream_may_end_only_between_messages() {
        let mut nothing: &[u8] = b"";
        assert_eq!(read(&mut nothing).await, Ok(None), "an end before any header byte is a clean close");
        for cut in [&b"X-Pad: 1\r\n"[..], b"Content-Le", b"\r"] {
            let mut reader = cut;
            assert_eq!(
                read(&mut reader).await,
                Err("the stream ended inside the headers".to_owned()),
                "{}",
                String::from_utf8_lossy(cut)
            );
        }
    }

    #[tokio::test]
    async fn a_body_that_is_not_json_leaves_the_stream_at_the_next_message() {
        let mut reader: &[u8] = b"Content-Length: 3\r\n\r\nnotContent-Length: 2\r\n\r\n{}";
        assert_eq!(read_frame(&mut reader).await, Ok(Some(b"not".to_vec())));
        assert_eq!(read(&mut reader).await, Ok(Some(json!({}))));
    }
}
