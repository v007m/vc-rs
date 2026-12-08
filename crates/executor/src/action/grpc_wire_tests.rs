use std::time::Duration;

use http::{HeaderMap, HeaderValue, StatusCode};
use vc_model::{ConnectionInfo, Exchange, HttpResponse, RenderedRequest, Timing};

use bytes::BytesMut;

use super::{framed, status, status_message, take_frame, timeout_header, unframed};

/// An exchange whose response has `status`, `headers` and `trailers`.
fn answered(
    code: u16,
    headers: &[(&'static str, &'static str)],
    trailers: &[(&'static str, &'static str)],
) -> Exchange {
    let map = |pairs: &[(&'static str, &'static str)]| {
        pairs
            .iter()
            .map(|&(name, value)| (http::HeaderName::from_static(name), HeaderValue::from_static(value)))
            .collect::<HeaderMap>()
    };
    let status = StatusCode::from_u16(code).unwrap();
    let response = HttpResponse {
        status,
        headers: map(headers),
        body: bytes::Bytes::new(),
        wire_size: 0,
        trailers: map(trailers),
    };
    let request = RenderedRequest::new(http::Method::POST, "grpc://x/a.B/C".parse().unwrap());
    Exchange {
        request,
        response,
        timing: Timing::default(),
        connection: ConnectionInfo::default(),
        messages: Vec::new(),
    }
}

#[test]
fn a_frame_is_a_flag_a_big_endian_length_and_the_message_and_unframes_back() {
    let frame = framed(b"abc").unwrap();
    assert_eq!(frame, [0, 0, 0, 0, 3, b'a', b'b', b'c']);
    let mut two = frame;
    two.extend(framed(b"").unwrap());
    assert_eq!(unframed(&two).unwrap(), [&b"abc"[..], &b""[..]]);
    assert_eq!(unframed(b"").unwrap(), Vec::<&[u8]>::new());
}

#[test]
fn a_body_that_is_not_whole_uncompressed_frames_does_not_unframe() {
    let cases: [(&[u8], &str); 3] = [
        (&[0, 0, 0], "the body ends inside a frame's 5-byte head (3 bytes left)"),
        (&[0, 0, 0, 0, 4, 1, 2], "a frame gives its message as 4 bytes, but 2 follow"),
        (&[1, 0, 0, 0, 0], "a message is compressed (`grpc-encoding`), which vc does not read"),
    ];
    for (body, why) in cases {
        assert_eq!(unframed(body), Err(why.to_owned()), "{body:?}");
    }
}

#[test]
fn the_timeout_header_is_whole_milliseconds_rounded_up_or_the_first_unit_that_fits() {
    let cases = [
        (Duration::from_micros(1), "1m"),
        (Duration::from_millis(1500), "1500m"),
        (Duration::from_millis(99_999_999), "99999999m"),
        (Duration::from_secs(100_000), "100000S"),
        (Duration::from_secs(100_000_000), "1666667M"),
        (Duration::from_secs(u64::MAX), "99999999H"),
    ];
    for (timeout, header) in cases {
        assert_eq!(timeout_header(timeout), header, "{timeout:?}");
    }
}

#[test]
fn the_status_is_the_grpc_status_trailer_then_header_then_the_http_status_s_mapping() {
    assert_eq!(status(&answered(200, &[("grpc-status", "3")], &[("grpc-status", "5")])), 5);
    assert_eq!(status(&answered(200, &[("grpc-status", " 7 ")], &[])), 7, "a trailers-only response");
    let mapped =
        [(400, 13), (401, 16), (403, 7), (404, 12), (429, 14), (502, 14), (503, 14), (504, 14), (500, 2), (200, 2)];
    for (http, code) in mapped {
        assert_eq!(status(&answered(http, &[], &[])), code, "{http}");
    }
    assert_eq!(status(&answered(503, &[], &[("grpc-status", "OK")])), 14, "an unreadable code falls back");
}

#[test]
fn the_status_message_is_percent_decoded_and_empty_when_absent() {
    let message = answered(200, &[], &[("grpc-message", "order%20o-9%20not%20found")]);
    assert_eq!(status_message(&message), "order o-9 not found");
    assert_eq!(status_message(&answered(200, &[("grpc-message", "in%20headers")], &[])), "in headers");
    assert_eq!(status_message(&answered(200, &[("grpc-message", "bad%FF")], &[])), "bad%FF", "not UTF-8: as sent");
    assert_eq!(status_message(&answered(200, &[], &[])), "");
}

#[test]
fn a_frame_is_taken_once_whole_and_what_follows_stays() {
    let mut buffer = BytesMut::from(&[0, 0, 0, 0, 2, b'h'][..]);
    assert_eq!(take_frame(&mut buffer), None, "the message is not all here");
    assert_eq!(buffer.len(), 6, "nothing is taken from a part frame");
    buffer.extend_from_slice(&[b'i', 0, 0]);
    assert_eq!(take_frame(&mut buffer), Some(Ok(bytes::Bytes::from_static(b"hi"))));
    assert_eq!(&buffer[..], [0, 0], "the next frame's start stays");
    assert_eq!(take_frame(&mut BytesMut::from(&[0, 0, 0, 0, 0][..])), Some(Ok(bytes::Bytes::new())));
    let compressed = take_frame(&mut BytesMut::from(&[1, 0, 0, 0, 0][..]));
    assert!(compressed.is_some_and(|taken| taken.is_err_and(|why| why.contains("compressed"))));
}
