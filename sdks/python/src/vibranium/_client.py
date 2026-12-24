"""JSON-RPC 2.0 over a pair of byte streams with `Content-Length` framing, on threads (D1044, D1072-D1074)."""

from __future__ import annotations

import json
import threading
import time
import traceback
import warnings
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass, field
from typing import Any, Protocol, TypeAlias

from vibranium._abort import Abort
from vibranium._errors import (
    BUSY,
    ENGINE_ERROR,
    METHOD_NOT_FOUND,
    ConnectionLost,
    EngineError,
    RpcError,
)
from vibranium._framing import FrameDecoder, FramingError, encode_frame
from vibranium._slots import Slots

MOST_CALLS = 64
"""The most requests `vc sdk serve` runs at once; past them it answers busy, but for cancel and release."""
_ALWAYS_THROUGH = frozenset({"engine/cancel", "engine/release"})
_BUSY_RETRIES = 4
"""How often a busy answer is retried, after 25, 50, 100 and 200 ms."""
_BUSY_BACKOFF = 0.025
_READ_SIZE = 1 << 16

RUN_EVENT = "engine/runEvent"
"""The notification a streamed `engine/run` sends for each event."""
CANCEL_REQUEST = "$/cancelRequest"
"""The notification vc sends when it gives up on a request it sent (D1073); never answered."""

RequestHandler: TypeAlias = Callable[[Any, threading.Event], Any]
"""Answers a request the sidecar sends; the event is set when vc cancels it."""
EventHandler: TypeAlias = Callable[[Any], None]
Message: TypeAlias = dict[str, Any]


class Source(Protocol):
    def read1(self, size: int = -1, /) -> bytes: ...


class Sink(Protocol):
    def write(self, data: bytes, /) -> int: ...
    def flush(self) -> None: ...


@dataclass
class _Pending:
    future: Future[Any]
    on_event: EventHandler | None
    failed: BaseException | None = field(default=None)


def _handler_error(error: BaseException) -> Message:
    stack = "".join(traceback.format_exception(error))
    return {"code": ENGINE_ERROR, "message": str(error), "data": {"stack": stack}}


def _to_error(error: object) -> RpcError:
    body = error if isinstance(error, dict) else {}
    code = body.get("code")
    message = str(body.get("message", ""))
    data = body.get("data")
    found = data.get("code") if isinstance(data, dict) else None
    if code == ENGINE_ERROR and isinstance(found, str):
        return EngineError(message, found, data)
    return RpcError(code if type(code) is int else 0, message, data)


class JsonRpcClient:
    """Requests wait on futures; a reader thread answers them, and the sidecar's own requests run on a pool.

    A request may take an event handler: the `engine/runEvent` notifications that carry its id go
    to it, before its result. A handler that raises fails only its request. At most `MOST_CALLS`
    requests are in flight; the rest wait in turn, and a busy answer is retried.
    """

    def __init__(self, source: Source, sink: Sink) -> None:
        self._sink = sink
        self._calls = Slots(MOST_CALLS)
        self._decoder = FrameDecoder()
        self._lock = threading.Lock()
        self._write_lock = threading.Lock()
        self._pending: dict[int, _Pending] = {}
        self._handlers: dict[str, RequestHandler] = {}
        self._serving: dict[str | int, threading.Event] = {}
        self._on_fail: list[Callable[[BaseException], None]] = []
        self._next_id = 1
        self._closed: BaseException | None = None
        self._pool = ThreadPoolExecutor(MOST_CALLS, thread_name_prefix="vibranium-callback")
        self._reader = threading.Thread(
            target=self._read_loop, args=(source,), name="vibranium-rpc", daemon=True
        )
        self._reader.start()

    @property
    def closed(self) -> bool:
        return self._closed is not None

    def request(
        self,
        method: str,
        params: object,
        on_event: EventHandler | None = None,
        queue: tuple[Abort | None, Callable[[], None] | None] = (None, None),
    ) -> Any:  # noqa: ANN401
        """Sends a request and waits for its result. While it waits for a call slot, the abort in
        `queue` takes it out unsent (D1069); its callback is told each time it goes out."""
        attempt = 0
        while True:
            try:
                if method in _ALWAYS_THROUGH:
                    return self._send_request(method, params, on_event, queue)
                with self._calls.hold(queue[0]):
                    return self._send_request(method, params, on_event, queue)
            except RpcError as error:
                if error.code != BUSY or attempt >= _BUSY_RETRIES:
                    raise
                time.sleep(_BUSY_BACKOFF * 2**attempt)
                attempt += 1

    def _send_request(
        self,
        method: str,
        params: object,
        on_event: EventHandler | None,
        queue: tuple[Abort | None, Callable[[], None] | None],
    ) -> Any:  # noqa: ANN401
        abort, on_sent = queue
        if abort is not None:
            abort.raise_if_aborted()
        if on_sent is not None:
            on_sent()
        future: Future[Any] = Future()
        with self._lock:
            if self._closed is not None:
                raise self._closed
            request_id = self._next_id
            self._next_id += 1
            self._pending[request_id] = _Pending(future, on_event)
        message = {"jsonrpc": "2.0", "id": request_id, "method": method, "params": params}
        self._send(message)
        return future.result()

    def serve(self, method: str, handler: RequestHandler) -> None:
        """Answers the sidecar's requests for `method` with `handler`; others get -32601."""
        self._handlers[method] = handler

    def on_fail(self, listener: Callable[[BaseException], None]) -> None:
        """Calls `listener` once, when the connection fails or closes."""
        with self._lock:
            if self._closed is None:
                self._on_fail.append(listener)
                return
            error = self._closed
        listener(error)

    def fail(self, error: BaseException) -> None:
        """Fails every request in flight, and every later one, with `error`."""
        with self._lock:
            if self._closed is not None:
                return
            self._closed = error
            pending = list(self._pending.values())
            self._pending.clear()
            serving = list(self._serving.values())
            self._serving.clear()
            listeners, self._on_fail = self._on_fail, []
        for item in pending:
            item.future.set_exception(item.failed or error)
        for event in serving:
            event.set()
        for listener in listeners:
            listener(error)
        self._pool.shutdown(wait=False, cancel_futures=True)

    def _send(self, message: Message) -> None:
        try:
            frame = encode_frame(message)
        except (FramingError, TypeError, ValueError) as error:
            self.fail(ConnectionLost(f"could not send a message: {error}"))
            return
        self._write(frame)

    def _write(self, frame: bytes) -> None:
        try:
            with self._write_lock:
                self._sink.write(frame)
                self._sink.flush()
        except (OSError, ValueError) as error:
            self.fail(ConnectionLost(f"could not write to the sidecar: {error}"))

    def _read_loop(self, source: Source) -> None:
        while self._closed is None:
            try:
                chunk = source.read1(_READ_SIZE)
            except (OSError, ValueError) as error:
                self.fail(ConnectionLost(f"could not read from the sidecar: {error}"))
                return
            if not chunk:
                self.fail(ConnectionLost("the sidecar closed its output"))
                return
            try:
                bodies = self._decoder.push(chunk)
            except FramingError as error:
                self.fail(ConnectionLost(f"the sidecar broke the framing: {error}"))
                return
            for body in bodies:
                self._dispatch(body)

    def _dispatch(self, body: str) -> None:
        try:
            message = json.loads(body)
        except ValueError:
            self.fail(ConnectionLost(f"the sidecar sent a message that is not JSON: {body[:80]}"))
            return
        if not isinstance(message, dict):
            self.fail(
                ConnectionLost(f"the sidecar sent a message that is not an object: {body[:80]}")
            )
            return
        if "method" in message:
            self._incoming(message)
            return
        if message.get("id", 0) is None and isinstance(message.get("error"), dict):
            error = message["error"]
            text = f"{error.get('message')} ({error.get('code')})"
            warnings.warn(f"the sidecar refused a message: {text}", RuntimeWarning, stacklevel=1)
            return
        self._answered(message)

    def _answered(self, message: Message) -> None:
        request_id = message.get("id")
        if type(request_id) is not int:
            return
        with self._lock:
            pending = self._pending.pop(request_id, None)
        if pending is None:
            return
        if pending.failed is not None:
            pending.future.set_exception(pending.failed)
        elif "error" in message:
            pending.future.set_exception(_to_error(message["error"]))
        else:
            pending.future.set_result(message.get("result"))

    def _incoming(self, message: Message) -> None:
        method = message.get("method")
        params = message.get("params")
        if method == RUN_EVENT:
            self._event(params)
            return
        if method == CANCEL_REQUEST:
            target = params.get("id") if isinstance(params, dict) else None
            if isinstance(target, str | int):
                with self._lock:
                    event = self._serving.get(target)
                if event is not None:
                    event.set()
            return
        request_id = message.get("id")
        if not isinstance(request_id, str | int):
            return
        handler = self._handlers.get(method) if isinstance(method, str) else None
        if handler is None:
            error = {"code": METHOD_NOT_FOUND, "message": f"the SDK has no method {method}"}
            self._send({"jsonrpc": "2.0", "id": request_id, "error": error})
            return
        cancelled = threading.Event()
        with self._lock:
            if self._closed is not None:
                return
            self._serving[request_id] = cancelled
            self._pool.submit(self._answer, request_id, handler, (params, cancelled))

    def _event(self, params: object) -> None:
        target_id = params.get("id") if isinstance(params, dict) else None
        if type(target_id) is not int:
            return
        with self._lock:
            target = self._pending.get(target_id)
        if target is None or target.on_event is None:
            return
        try:
            target.on_event(params)
        except Exception as error:
            target.failed = error
            target.on_event = None

    def _answer(
        self, request_id: str | int, handler: RequestHandler, call: tuple[object, threading.Event]
    ) -> None:
        """Runs `handler` and answers, unless vc cancelled the request or the connection is gone.
        An answer over the frame limit or not JSON is answered -32000 instead (D1074)."""
        params, cancelled = call
        reply: Message
        try:
            result = handler(params, cancelled)
            reply = {"jsonrpc": "2.0", "id": request_id, "result": result}
        except Exception as error:
            reply = {"jsonrpc": "2.0", "id": request_id, "error": _handler_error(error)}
        finally:
            with self._lock:
                if self._serving.get(request_id) is cancelled:
                    del self._serving[request_id]
        if cancelled.is_set() or self._closed is not None:
            return
        try:
            frame = encode_frame(reply)
        except (FramingError, TypeError, ValueError) as error:
            frame = encode_frame(
                {"jsonrpc": "2.0", "id": request_id, "error": _handler_error(error)}
            )
        self._write(frame)
