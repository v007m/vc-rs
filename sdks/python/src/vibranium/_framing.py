"""`Content-Length` framing, as LSP and `vc sdk serve` frame JSON-RPC messages (D1044)."""

from __future__ import annotations

import json
import re

MAX_MESSAGE = 16 * 1024 * 1024
"""The largest message either side sends, as `vc sdk serve` caps it."""

_MAX_HEADER = 8 * 1024
"""The most header bytes read before a header block is called malformed."""
_MAX_LINE = 1024
"""The longest header line, its line ending included, as `vc sdk serve` reads them."""
_DIGITS = re.compile(r"[0-9]+")


class FramingError(Exception):
    """A stream that does not follow the `Content-Length` framing."""


def _over(length: int) -> FramingError:
    return FramingError(f"a message of {length} bytes is over the {MAX_MESSAGE}-byte limit")


def encode_frame(message: object) -> bytes:
    """One message as compact JSON with its `Content-Length` header; an error past `MAX_MESSAGE`."""
    body = json.dumps(message, separators=(",", ":"), ensure_ascii=False, allow_nan=False)
    data = body.encode("utf-8")
    if len(data) > MAX_MESSAGE:
        raise _over(len(data))
    return b"Content-Length: %d\r\n\r\n" % len(data) + data


def _header_length(line: str) -> int | None:
    """A header line's `Content-Length`; `None` for any other line, as vc skips them."""
    name, colon, value = line.partition(":")
    if not colon or name.strip().lower() != "content-length":
        return None
    value = value.strip()
    if not _DIGITS.fullmatch(value):
        raise FramingError(f"Content-Length is not a number: {value}")
    length = int(value)
    if length > MAX_MESSAGE:
        raise _over(length)
    return length


def _line_text(raw: bytes | bytearray) -> str:
    try:
        return bytes(raw).decode("utf-8").rstrip()
    except UnicodeDecodeError:
        raise FramingError("a header line is not UTF-8") from None


class FrameDecoder:
    """Cuts a byte stream into message bodies; after a `FramingError` it refuses more input."""

    def __init__(self) -> None:
        self._buffer = bytearray()
        self._failed: FramingError | None = None

    @property
    def pending(self) -> int:
        """Bytes held back for a message not yet complete."""
        return len(self._buffer)

    def push(self, chunk: bytes) -> list[str]:
        """The whole message bodies the chunk completes, as UTF-8 text."""
        if self._failed is not None:
            raise self._failed
        self._buffer += chunk
        bodies: list[str] = []
        try:
            while (body := self._next()) is not None:
                bodies.append(body)
        except FramingError as error:
            self._failed = error
            raise
        return bodies

    def _next(self) -> str | None:
        header = self._header()
        if header is None:
            return None
        length, start = header
        if len(self._buffer) < start + length:
            return None
        body = bytes(self._buffer[start : start + length])
        del self._buffer[: start + length]
        try:
            return body.decode("utf-8")
        except UnicodeDecodeError:
            raise FramingError("a message body is not UTF-8") from None

    def _header(self) -> tuple[int, int] | None:
        """The body's length and where it starts, or `None` while the header block is arriving."""
        length: int | None = None
        at = 0
        buffer = self._buffer
        while True:
            end = buffer.find(b"\n", at)
            used = (len(buffer) + 1 if end < 0 else end + 1) - at
            if used > _MAX_LINE:
                raise FramingError(f"a header line is over {_MAX_LINE} bytes")
            if end < 0 or end + 1 > _MAX_HEADER:
                if len(buffer) > _MAX_HEADER:
                    raise FramingError("a header block never ends")
                return None
            line = _line_text(buffer[at:end])
            at = end + 1
            if line == "":
                if length is None:
                    raise FramingError("a message has no Content-Length header")
                return length, at
            found = _header_length(line)
            length = length if found is None else found
