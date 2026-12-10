"""Content-Length framing, the abortable slots, and the JSON-RPC client over a pair of pipes."""

from __future__ import annotations

import contextlib
import json
import os
import threading
import time
from collections.abc import Callable, Iterator
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass, field
from typing import Any

import pytest
from conftest import wait_for

from vibranium import Abort, Cancelled, ConnectionLost, EngineError, RpcError
from vibranium._client import MOST_CALLS, JsonRpcClient
from vibranium._events import EventStream
from vibranium._framing import MAX_MESSAGE, FrameDecoder, FramingError, encode_frame
from vibranium._slots import Slots


def frame(text: str) -> bytes:
    data = text.encode()
    return b"Content-Length: %d\r\n\r\n" % len(data) + data


def decode(data: bytes) -> list[str]:
    return FrameDecoder().push(data)


def pad(size: int) -> str:
    return "X-Pad: " + "a" * (size - len("X-Pad: "))


class TestFraming:
    def test_encodes_a_message_with_its_byte_length(self):
        assert encode_frame({"a": "é"}) == 'Content-Length: 10\r\n\r\n{"a":"é"}'.encode()

    def test_waits_for_the_rest_of_a_partial_frame_split_anywhere(self):
        data = frame('{"id":1,"text":"héllo"}')
        for cut in range(1, len(data)):
            decoder = FrameDecoder()
            assert decoder.push(data[:cut]) == []
            assert decoder.push(data[cut:]) == ['{"id":1,"text":"héllo"}']
            assert decoder.pending == 0

    def test_gives_two_frames_in_one_chunk_and_keeps_the_start_of_a_third(self):
        decoder = FrameDecoder()
        third = frame('{"c":3}')
        assert decoder.push(frame('{"a":1}') + frame('{"b":2}') + third[:5]) == [
            '{"a":1}',
            '{"b":2}',
        ]
        assert decoder.pending == 5
        assert decoder.push(third[5:]) == ['{"c":3}']

    def test_ignores_other_headers_and_reads_the_length_case_insensitively(self):
        chunk = b"content-type: application/vscode-jsonrpc\r\ncontent-length: 2\r\n\r\n{}"
        assert decode(chunk) == ["{}"]

    def test_skips_a_header_line_with_no_colon_and_reads_lines_up_to_1_kib(self):
        long = "X-Pad: " + "a" * 1000
        assert decode(f"garbage\r\n{long}\r\nContent-Length: 2\r\n\r\n{{}}".encode()) == ["{}"]

    def test_ends_the_header_block_at_the_first_empty_line_with_crlf_or_lf(self):
        lf = b'Content-Length: 2\n\n{}Content-Length: 7\r\n\n{"a":1}'
        for cut in range(len(lf) + 1):
            decoder = FrameDecoder()
            assert decoder.push(lf[:cut]) + decoder.push(lf[cut:]) == ["{}", '{"a":1}']
            assert decoder.pending == 0
        assert decode(b"X-One: 1\nContent-Length: 2\r\nX-Two: 2\n\r\n{}") == ["{}"]
        assert decode(b"Content-Length: 9\r\nContent-Length: 2\r\n  \t\r\n{}") == ["{}"]

    def test_reads_a_16_mib_frame_in_64_kib_chunks(self):
        text = json.dumps("x" * (MAX_MESSAGE - 2))
        whole = frame(text)
        decoder = FrameDecoder()
        bodies: list[str] = []
        for at in range(0, len(whole), 64 * 1024):
            bodies += decoder.push(whole[at : at + 64 * 1024])
        assert len(bodies) == 1
        assert bodies[0] == text
        assert decoder.pending == 0

    def test_reads_header_lines_as_utf8(self):
        assert decode("X-Name: é\r\nContent-Length: 2\r\n\u00a0\r\n{}".encode()) == ["{}"]
        with pytest.raises(FramingError, match="a header line is not UTF-8"):
            decode(b"X: \xff\r\n")

    def test_counts_the_1_kib_line_limit_with_the_line_ending(self):
        assert decode(f"{pad(1023)}\nContent-Length: 2\n\n{{}}".encode()) == ["{}"]
        assert decode(f"{pad(1022)}\r\nContent-Length: 2\r\n\r\n{{}}".encode()) == ["{}"]
        with pytest.raises(FramingError, match="a header line is over 1024 bytes"):
            decode(pad(1024).encode())
        assert decode(pad(1023).encode()) == []
        with pytest.raises(FramingError, match="a header line is over 1024 bytes"):
            decode(f"{pad(1024)}\nContent-Length: 2\n\n{{}}".encode())

    def test_refuses_a_header_line_over_1_kib_before_it_ends(self):
        with pytest.raises(FramingError, match="over 1024 bytes"):
            decode(("X-Pad: " + "a" * 2000).encode())
        with pytest.raises(FramingError, match="over 1024 bytes"):
            decode(("X-Pad: " + "a" * 1100 + "\r\nContent-Length: 2\r\n\r\n{}").encode())

    def test_refuses_a_frame_over_the_limit_before_reading_its_body(self):
        with pytest.raises(FramingError, match="over the 16777216-byte limit"):
            decode(b"Content-Length: %d\r\n\r\n" % (MAX_MESSAGE + 1))
        with pytest.raises(FramingError):
            encode_frame({"text": "x" * MAX_MESSAGE})

    @pytest.mark.parametrize(
        ("text", "error"),
        [
            ("Content-Length: ten\r\n\r\n", "not a number: ten"),
            ("Content-Length: -1\r\n\r\n", "not a number"),
            ("Content-Type: x\r\n\r\n", "no Content-Length"),
            ("garbage\r\n\r\n", "no Content-Length"),
            ("\n{}", "no Content-Length"),
            ("X: 1\n" * 2000, "never ends"),
            ("X: 1\r\n" * 2000, "never ends"),
        ],
    )
    def test_refuses_bad_headers(self, text: str, error: str):
        with pytest.raises(FramingError, match=error):
            decode(text.encode())

    def test_stays_failed_after_a_bad_header(self):
        decoder = FrameDecoder()
        with pytest.raises(FramingError):
            decoder.push(b"nope\r\n\r\n")
        with pytest.raises(FramingError):
            decoder.push(frame("{}"))


class TestSlotsAndAbort:
    def test_grants_slots_first_in_first_out(self):
        slots = Slots(1)
        slots.acquire()
        order: list[int] = []

        def take(n: int) -> None:
            slots.acquire()
            order.append(n)
            slots.release()

        threads = []
        for n in range(3):
            thread = threading.Thread(target=take, args=(n,))
            thread.start()
            threads.append(thread)
            wait_for(lambda n=n: slots.waiting == n + 1)
        slots.release()
        for thread in threads:
            thread.join(5)
        assert order == [0, 1, 2]
        assert slots.held == 0

    def test_an_abort_takes_a_waiter_out_of_the_queue_with_its_reason(self):
        slots = Slots(1)
        slots.acquire()
        abort = Abort()
        with ThreadPoolExecutor(1) as pool:
            waiting = pool.submit(slots.acquire, abort)
            wait_for(lambda: slots.waiting == 1)
            reason = RuntimeError("the user pressed stop")
            abort.abort(reason)
            with pytest.raises(RuntimeError) as raised:
                waiting.result(5)
        assert raised.value is reason
        assert slots.waiting == 0
        slots.release()
        assert slots.held == 0

    def test_an_aborted_abort_refuses_at_once_and_tells_late_listeners(self):
        abort = Abort()
        told: list[str] = []
        stop = abort.listen(lambda: told.append("early"))
        forgotten = abort.listen(lambda: told.append("forgotten"))
        forgotten()
        abort.abort()
        abort.abort(RuntimeError("second"))
        abort.listen(lambda: told.append("late"))
        stop()
        assert told == ["early", "late"]
        assert isinstance(abort.reason, Cancelled)
        with pytest.raises(Cancelled):
            Slots(1).acquire(abort)

    def test_an_event_stream_replays_from_the_start_and_ends_with_its_error(self):
        stream: EventStream[int] = EventStream()
        stream.push(1)
        seen: list[int] = []
        error = RuntimeError("broke")

        def read() -> None:
            with pytest.raises(RuntimeError) as raised:
                seen.extend(stream)
            assert raised.value is error

        reader = threading.Thread(target=read)
        reader.start()
        stream.push(2)
        stream.end(error)
        stream.push(3)
        reader.join(5)
        assert seen == [1, 2]
        replay: list[int] = []
        with pytest.raises(RuntimeError):
            replay.extend(stream)
        assert replay == [1, 2]


@dataclass
class Wired:
    """A client wired to a scripted server: `reply` gets each request the client sends."""

    client: JsonRpcClient
    to_client: Any
    seen: list[dict[str, Any]] = field(default_factory=list)

    def send(self, message: dict[str, Any]) -> None:
        self.to_client.write(encode_frame({"jsonrpc": "2.0", **message}))
        self.to_client.flush()

    def write(self, data: bytes) -> None:
        self.to_client.write(data)
        self.to_client.flush()


Reply = Callable[[dict[str, Any], Callable[[dict[str, Any]], None]], None]


@pytest.fixture
def wired() -> Iterator[Callable[..., Wired]]:
    opened: list[Wired] = []

    def make(reply: Reply | None = None) -> Wired:
        client_in, server_out = os.pipe()
        server_in, client_out = os.pipe()
        to_client = os.fdopen(server_out, "wb")
        client = JsonRpcClient(os.fdopen(client_in, "rb"), os.fdopen(client_out, "wb"))
        made = Wired(client, to_client)

        def serve() -> None:
            decoder = FrameDecoder()
            with os.fdopen(server_in, "rb") as source:
                while chunk := source.read1(65536):
                    for body in decoder.push(chunk):
                        message = json.loads(body)
                        made.seen.append(message)
                        if reply is not None:
                            reply(message, made.send)

        threading.Thread(target=serve, daemon=True).start()
        opened.append(made)
        return made

    yield make
    for made in opened:
        made.client.fail(ConnectionLost("the test ended"))
        with contextlib.suppress(OSError):
            made.to_client.close()


def in_background(work: Callable[[], Any]) -> Future[Any]:
    future: Future[Any] = Future()

    def go() -> None:
        try:
            future.set_result(work())
        except BaseException as error:
            future.set_exception(error)

    threading.Thread(target=go, daemon=True).start()
    return future


class TestClient:
    def test_matches_responses_to_requests_by_id_in_any_order(self, wired):
        held: list[dict[str, Any]] = []

        def reply(message, send):
            held.append(message)
            if len(held) == 2:
                for item in reversed(held):
                    send({"id": item["id"], "result": item["params"]})

        made = wired(reply)
        a = in_background(lambda: made.client.request("x", {"n": 1}))
        b = in_background(lambda: made.client.request("x", {"n": 2}))
        assert a.result(5) == {"n": 1}
        assert b.result(5) == {"n": 2}

    def test_sends_json_rpc_2_requests(self, wired):
        made = wired(lambda m, send: send({"id": m["id"], "result": None}))
        made.client.request("engine/compile", {"overlay": {}})
        assert made.seen == [
            {"jsonrpc": "2.0", "id": 1, "method": "engine/compile", "params": {"overlay": {}}}
        ]

    def test_routes_run_events_to_their_request_by_id_before_its_result(self, wired):
        def reply(m, send):
            send({"method": "engine/runEvent", "params": {"id": m["id"], "event": {"seq": "1"}}})
            send({"method": "engine/runEvent", "params": {"id": 99, "event": {"seq": "other"}}})
            send({"method": "engine/runEvent", "params": {"id": m["id"], "event": {"seq": "2"}}})
            send({"id": m["id"], "result": None})

        events: list[Any] = []
        wired(reply).client.request("engine/run", {}, events.append)
        assert events == [{"id": 1, "event": {"seq": "1"}}, {"id": 1, "event": {"seq": "2"}}]

    def test_fails_only_the_request_whose_event_handler_raises(self, wired):
        made = wired()

        def bad_handler(_):
            raise ValueError("bad event")

        events: list[Any] = []
        bad = in_background(lambda: made.client.request("engine/run", {}, bad_handler))
        wait_for(lambda: len(made.seen) == 1)
        good = in_background(lambda: made.client.request("engine/run", {}, events.append))
        wait_for(lambda: len(made.seen) == 2)
        made.send({"method": "engine/runEvent", "params": {"id": 1, "event": {"seq": "1"}}})
        made.send({"method": "engine/runEvent", "params": {"id": 2, "event": {"seq": "1"}}})
        made.send({"method": "engine/runEvent", "params": {"id": 1, "event": {"seq": "2"}}})
        made.send({"id": 1, "result": None})
        made.send({"id": 2, "result": None})
        with pytest.raises(ValueError, match="bad event"):
            bad.result(5)
        assert good.result(5) is None
        assert events == [{"id": 2, "event": {"seq": "1"}}]
        assert not made.client.closed

    def test_holds_the_slot_of_a_failed_event_handler_until_its_answer(self, wired):
        made = wired()
        handled = [0]

        def failing_handler(_):
            handled[0] += 1
            raise ValueError("bad event")

        failing = [
            in_background(lambda: made.client.request("engine/run", {}, failing_handler))
            for _ in range(MOST_CALLS)
        ]
        wait_for(lambda: len(made.seen) == MOST_CALLS)
        for request_id in range(1, MOST_CALLS + 1):
            for seq in ("1", "2"):
                params = {"id": request_id, "event": {"seq": seq}}
                made.send({"method": "engine/runEvent", "params": params})
        following = in_background(lambda: made.client.request("x", {}))
        time.sleep(0.05)
        assert handled[0] == MOST_CALLS
        assert not any(item.done() for item in failing)
        assert len(made.seen) == MOST_CALLS
        first = next(m["id"] for m in made.seen)
        made.send({"id": first, "result": None})
        wait_for(lambda: len(made.seen) == MOST_CALLS + 1)
        made.send({"id": made.seen[-1]["id"], "result": "ok"})
        assert following.result(5) == "ok"
        made.client.fail(ConnectionLost("closed"))
        for item in failing:
            with pytest.raises(ValueError, match="bad event"):
                item.result(5)

    def test_maps_errors_with_the_connect_code_for_engine_errors(self, wired):
        def reply(m, send):
            if m["method"] == "engine":
                error = {"code": -32000, "message": "no run 9", "data": {"code": "not_found"}}
            else:
                error = {"code": -32601, "message": "unknown method"}
            send({"id": m["id"], "error": error})

        made = wired(reply)
        with pytest.raises(EngineError) as engine:
            made.client.request("engine", {})
        assert (engine.value.code, engine.value.connect_code) == (-32000, "not_found")
        assert engine.value.message == "no run 9"
        with pytest.raises(RpcError) as other:
            made.client.request("other", {})
        assert not isinstance(other.value, EngineError)
        assert other.value.code == -32601

    def test_answers_a_server_request_it_has_no_handler_for_with_method_not_found(self, wired):
        made = wired()
        made.send({"id": "cb", "method": "callback.invoke", "params": {"id": "f", "input": {}}})
        made.send({"id": 7, "method": "something/else", "params": {}})
        made.send({"method": "a/notification", "params": {}})
        wait_for(lambda: len(made.seen) == 2)
        time.sleep(0.02)
        assert made.seen == [
            {
                "jsonrpc": "2.0",
                "id": "cb",
                "error": {"code": -32601, "message": "the SDK has no method callback.invoke"},
            },
            {
                "jsonrpc": "2.0",
                "id": 7,
                "error": {"code": -32601, "message": "the SDK has no method something/else"},
            },
        ]
        assert not made.client.closed

    def test_answers_a_served_request_while_its_own_call_waits(self, wired):
        made = wired()
        made.client.serve("callback.invoke", lambda params, _: params.get("x"))
        own = in_background(lambda: made.client.request("engine/run", {}))
        wait_for(lambda: len(made.seen) == 1)
        made.send({"id": "vc:1", "method": "callback.invoke", "params": {"x": 3}})
        made.send({"id": "vc:2", "method": "callback.invoke", "params": {}})
        wait_for(lambda: len(made.seen) == 3)
        assert sorted(made.seen[1:], key=lambda m: m["id"]) == [
            {"jsonrpc": "2.0", "id": "vc:1", "result": 3},
            {"jsonrpc": "2.0", "id": "vc:2", "result": None},
        ]
        made.send({"id": 1, "result": "done"})
        assert own.result(5) == "done"

    def test_answers_a_raise_with_32000_the_message_and_the_stack(self, wired):
        made = wired()

        def wrong(_params, _cancelled):
            raise ValueError("total is wrong")

        made.client.serve("callback.invoke", wrong)
        made.send({"id": "vc:1", "method": "callback.invoke", "params": {}})
        wait_for(lambda: len(made.seen) == 1)
        answer = made.seen[0]
        assert answer["id"] == "vc:1"
        assert answer["error"]["code"] == -32000
        assert answer["error"]["message"] == "total is wrong"
        assert answer["error"]["data"]["stack"].startswith("Traceback (most recent call last):")
        assert "ValueError: total is wrong" in answer["error"]["data"]["stack"]

    def test_answers_32000_for_an_answer_over_the_limit_or_not_json(self, wired):
        made = wired()
        made.client.serve("big", lambda *_: "x" * MAX_MESSAGE)
        cyclic: dict[str, Any] = {}
        cyclic["self"] = cyclic
        made.client.serve("cyclic", lambda *_: cyclic)
        made.send({"id": "vc:1", "method": "big", "params": {}})
        wait_for(lambda: len(made.seen) == 1)
        made.send({"id": "vc:2", "method": "cyclic", "params": {}})
        wait_for(lambda: len(made.seen) == 2)
        big, circular = made.seen
        assert big["id"] == "vc:1"
        assert big["error"]["code"] == -32000
        assert "limit" in big["error"]["message"]
        assert circular["id"] == "vc:2"
        assert "Circular" in circular["error"]["message"]
        assert not made.client.closed

    def test_cancels_a_served_request_on_cancel_request_and_never_answers_it(self, wired):
        made = wired()
        cancelled: list[bool] = []

        def slow(_params, event: threading.Event):
            cancelled.append(event.wait(5))
            return "late"

        made.client.serve("slow", slow)
        made.send({"id": "vc:9", "method": "slow", "params": {}})
        time.sleep(0.02)
        made.send({"method": "$/cancelRequest", "params": {"id": "vc:9"}})
        made.send({"method": "$/cancelRequest", "params": {"id": "vc:unknown"}})
        wait_for(lambda: cancelled == [True])
        time.sleep(0.05)
        assert made.seen == []
        assert not made.client.closed

    def test_cancels_every_served_request_when_the_connection_fails(self, wired):
        made = wired()
        started = threading.Event()
        cancelled: list[bool] = []

        def hang(_params, event: threading.Event):
            started.set()
            cancelled.append(event.wait(5))

        made.client.serve("slow", hang)
        made.send({"id": "vc:1", "method": "slow", "params": {}})
        assert started.wait(5)
        made.client.fail(ConnectionLost("gone"))
        wait_for(lambda: cancelled == [True])

    def test_fails_every_request_when_the_stream_breaks_the_framing(self, wired):
        made = wired()
        pending = in_background(lambda: made.client.request("x", {}))
        wait_for(lambda: len(made.seen) == 1)
        made.write(b"Content-Length: x\r\n\r\n")
        with pytest.raises(ConnectionLost, match="broke the framing: Content-Length is not a"):
            pending.result(5)
        with pytest.raises(ConnectionLost):
            made.client.request("y", {})

    def test_fails_every_request_when_the_stream_closes(self, wired):
        made = wired()
        pending = in_background(lambda: made.client.request("x", {}))
        wait_for(lambda: len(made.seen) == 1)
        made.to_client.close()
        with pytest.raises(ConnectionLost, match="closed its output"):
            pending.result(5)

    def test_fails_every_request_on_an_error_with_a_null_id(self, wired):
        def reply(m, send):
            if m["method"] == "bad":
                send({"id": None, "error": {"code": -32700, "message": "not JSON"}})

        made = wired(reply)
        waiting = in_background(lambda: made.client.request("slow", {}))
        wait_for(lambda: len(made.seen) == 1)
        with pytest.raises(ConnectionLost, match=r"refused a message: not JSON \(-32700\)"):
            made.client.request("bad", {})
        with pytest.raises(ConnectionLost):
            waiting.result(5)
        with pytest.raises(ConnectionLost):
            made.client.request("later", {})

    def test_fails_on_a_body_that_is_not_json(self, wired):
        made = wired()
        pending = in_background(lambda: made.client.request("x", {}))
        wait_for(lambda: len(made.seen) == 1)
        made.write(b"Content-Length: 3\r\n\r\n{x}")
        with pytest.raises(ConnectionLost, match="not JSON"):
            pending.result(5)

    def test_retries_a_busy_answer_then_gives_up_after_four_retries(self, wired):
        refusals = [0]

        def reply(m, send):
            refusals[0] += 1
            if m["method"] == "flaky" and refusals[0] > 2:
                send({"id": m["id"], "result": "ok"})
                return
            send({"id": m["id"], "error": {"code": -32001, "message": f"busy {refusals[0]}"}})

        made = wired(reply)
        assert made.client.request("flaky", {}) == "ok"
        refusals[0] = 0
        with pytest.raises(RpcError, match=r"busy 5$"):
            made.client.request("always", {})

    def test_never_sends_a_queued_request_that_aborts_and_lets_cancel_and_release_through(
        self, wired
    ):
        made = wired()
        holding = [in_background(lambda: made.client.request("hold", {})) for _ in range(64)]
        wait_for(lambda: len(made.seen) == MOST_CALLS)
        abort = Abort()
        queued = in_background(lambda: made.client.request("queued", {}, None, (abort, None)))
        time.sleep(0.02)
        abort.abort()
        with pytest.raises(Cancelled):
            queued.result(5)
        released = in_background(lambda: made.client.request("engine/release", {}))
        wait_for(lambda: len(made.seen) == MOST_CALLS + 1)
        assert made.seen[-1]["method"] == "engine/release"
        made.send({"id": made.seen[-1]["id"], "result": {}})
        assert released.result(5) == {}
        for message in made.seen[:MOST_CALLS]:
            made.send({"id": message["id"], "result": None})
        for item in holding:
            item.result(5)
        time.sleep(0.02)
        assert all(m["method"] != "queued" for m in made.seen)
