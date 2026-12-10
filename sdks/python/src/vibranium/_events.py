"""Run events as `vc run --reporter json` streams them, and a stream several readers iterate."""

from __future__ import annotations

import threading
from collections.abc import Iterator
from dataclasses import dataclass
from typing import Generic, TypeVar

from google.protobuf.message import Message

from vibranium.engine.v1 import events_pb2 as events_pb

T = TypeVar("T")

_JSON_NAMES = {
    f.name: f.json_name for f in events_pb.RunEvent.DESCRIPTOR.oneofs_by_name["kind"].fields
}


@dataclass(frozen=True)
class RunEvent:
    """One run event: its kind (the JSON name, such as `testFinished`), sequence number and data."""

    type: str
    seq: int
    data: Message
    """The event's message, such as an `events_pb2.TestFinished`."""


def to_run_event(event: events_pb.RunEvent) -> RunEvent | None:
    """The event's kind and data; `None` for a kind this SDK does not know (a newer `vc`)."""
    kind = event.WhichOneof("kind")
    if kind is None:
        return None
    return RunEvent(_JSON_NAMES[kind], event.seq, getattr(event, kind))


class EventStream(Generic[T]):
    """Items that arrive while readers iterate them: each reader gets every item from the start,
    then waits for more until the stream ends, or raises the error it failed with."""

    def __init__(self) -> None:
        self._items: list[T] = []
        self._done = False
        self._error: BaseException | None = None
        self._changed = threading.Condition()

    def push(self, item: T) -> None:
        with self._changed:
            if self._done:
                return
            self._items.append(item)
            self._changed.notify_all()

    def end(self, error: BaseException | None = None) -> None:
        with self._changed:
            if self._done:
                return
            self._done = True
            self._error = error
            self._changed.notify_all()

    def __iter__(self) -> Iterator[T]:
        index = 0
        while True:
            with self._changed:
                while index >= len(self._items) and not self._done:
                    self._changed.wait()
                items = self._items[index:]
                done, error = self._done, self._error
            yield from items
            index += len(items)
            if done and not items:
                if error is not None:
                    raise error
                return
