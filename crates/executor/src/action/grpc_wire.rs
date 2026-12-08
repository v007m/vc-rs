//! gRPC on the wire (D780, D786): the 5-byte length-prefixed message frame, the `grpc-timeout`
//! header, and the status and message a response carries.

use std::borrow::Cow;
use std::time::Duration;

use bytes::{Buf, Bytes, BytesMut};
use percent_encoding::percent_decode;
use vc_model::Exchange;

/// The head of a frame: a compressed flag, then the message's length as a big-endian `u32`.
const HEAD: usize = 5;

/// The trailer (or, in a trailers-only response, header) holding the status code.
const GRPC_STATUS: &str = "grpc-status";

/// The trailer holding the status message, percent-encoded.
const GRPC_MESSAGE: &str = "grpc-message";

/// The most digits a `grpc-timeout` value may have.
const TIMEOUT_MAX: u128 = 99_999_999;

/// The `grpc-timeout` units from the finest, each with its length in milliseconds.
const TIMEOUT_UNITS: [(u128, char); 4] = [(1, 'm'), (1000, 'S'), (60_000, 'M'), (3_600_000, 'H')];

/// gRPC's `UNKNOWN`, for a response that names no status its HTTP status maps from.
const UNKNOWN: u8 = 2;

/// Why a compressed message is not read.
const COMPRESSED: &str = "a message is compressed (`grpc-encoding`), which vc does not read";

/// The gRPC code an HTTP status maps to when a response carries no `grpc-status`, as gRPC's
/// "HTTP to gRPC status code mapping" gives it; any other HTTP status is `UNKNOWN`.
const FROM_HTTP: [(u16, u8); 8] =
    [(400, 13), (401, 16), (403, 7), (404, 12), (429, 14), (502, 14), (503, 14), (504, 14)];

/// `message` as one uncompressed frame.
///
/// # Errors
///
/// A message when `message` is too long for a frame's length (4 GiB).
pub fn framed(message: &[u8]) -> Result<Vec<u8>, String> {
    let length = u32::try_from(message.len()).map_err(|_| "the message is longer than a frame holds (4 GiB)")?;
    let mut frame = Vec::with_capacity(HEAD + message.len());
    frame.push(0);
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(message);
    Ok(frame)
}

/// The messages of `body`, a run of whole uncompressed frames.
///
/// # Errors
///
/// Why `body` is not such a run: it ends inside a frame, or a frame is compressed.
pub fn unframed(body: &[u8]) -> Result<Vec<&[u8]>, String> {
    let mut rest = body;
    let mut messages = Vec::new();
    while !rest.is_empty() {
        let Some((&[flag, a, b, c, d], tail)) = rest.split_first_chunk::<HEAD>() else {
            return Err(format!("the body ends inside a frame's 5-byte head ({} bytes left)", rest.len()));
        };
        if flag != 0 {
            return Err(COMPRESSED.to_owned());
        }
        let length = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap_or(usize::MAX);
        let Some((message, after)) = tail.split_at_checked(length) else {
            return Err(format!("a frame gives its message as {length} bytes, but {} follow", tail.len()));
        };
        messages.push(message);
        rest = after;
    }
    Ok(messages)
}

/// The message of the first whole frame at the front of `buffer`, taken from it as a stream's
/// messages arrive (D829): `None` while the frame is not all there, an error for a compressed
/// one, which leaves `buffer` as it was.
pub fn take_frame(buffer: &mut BytesMut) -> Option<Result<Bytes, String>> {
    let (&[flag, a, b, c, d], rest) = buffer.split_first_chunk::<HEAD>()?;
    if flag != 0 {
        return Some(Err(COMPRESSED.to_owned()));
    }
    let length = usize::try_from(u32::from_be_bytes([a, b, c, d])).unwrap_or(usize::MAX);
    if rest.len() < length {
        return None;
    }
    buffer.advance(HEAD);
    Some(Ok(buffer.split_to(length).freeze()))
}

/// `timeout` as a `grpc-timeout` value: whole milliseconds rounded up, or the finest coarser
/// unit whose count fits the header's 8 digits.
#[must_use]
pub fn timeout_header(timeout: Duration) -> String {
    let millis = timeout.as_nanos().div_ceil(1_000_000);
    let fits =
        TIMEOUT_UNITS.iter().map(|&(per, unit)| (millis.div_ceil(per), unit)).find(|&(count, _)| count <= TIMEOUT_MAX);
    let (count, unit) = fits.unwrap_or((TIMEOUT_MAX, 'H'));
    format!("{count}{unit}")
}

/// The gRPC status code `exchange`'s response carries: `grpc-status` from its trailers, or from
/// its headers in a trailers-only response; without one, the code its HTTP status maps to.
#[must_use]
pub fn status(exchange: &Exchange) -> u8 {
    let written = trailer(exchange, GRPC_STATUS).and_then(|text| text.trim().parse::<u8>().ok());
    written.unwrap_or_else(|| from_http(exchange.response.status.as_u16()))
}

/// The status message `exchange`'s response carries, percent-decoded; empty when it has none.
#[must_use]
pub fn status_message(exchange: &Exchange) -> String {
    trailer(exchange, GRPC_MESSAGE).map_or_else(String::new, |text| {
        percent_decode(text.as_bytes()).decode_utf8().map_or_else(|_| text.to_owned(), Cow::into_owned)
    })
}

/// The gRPC code an HTTP status maps to.
fn from_http(status: u16) -> u8 {
    FROM_HTTP.iter().find(|&&(http, _)| http == status).map_or(UNKNOWN, |&(_, code)| code)
}

/// The text of the trailer `name`, or of the header for a trailers-only response.
fn trailer<'e>(exchange: &'e Exchange, name: &str) -> Option<&'e str> {
    let response = &exchange.response;
    let value = response.trailers.get(name).or_else(|| response.headers.get(name))?;
    value.to_str().ok()
}

#[cfg(test)]
#[path = "grpc_wire_tests.rs"]
mod tests;
