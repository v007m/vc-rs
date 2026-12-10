"""A first-in, first-out counting semaphore whose waits can be aborted."""

from __future__ import annotations

import threading
from collections import deque
from collections.abc import Iterator
from contextlib import contextmanager

from vibranium._abort import Abort

MOST_PINNED = 64
"""How many programs one `vc sdk serve` session keeps pinned at once (D1046)."""


class _Waiter:
    def __init__(self) -> None:
        self.event = threading.Event()
        self.granted = False


class Slots:
    """At most `size` holders at once; the rest wait in turn."""

    def __init__(self, size: int) -> None:
        self._size = size
        self._held = 0
        self._waiting: deque[_Waiter] = deque()
        self._lock = threading.Lock()

    @property
    def held(self) -> int:
        with self._lock:
            return self._held

    @property
    def waiting(self) -> int:
        with self._lock:
            return len(self._waiting)

    def acquire(self, abort: Abort | None = None) -> None:
        """Takes a slot, waiting in turn; an abort while waiting leaves the queue and raises its reason."""
        with self._lock:
            if abort is not None:
                abort.raise_if_aborted()
            if self._held < self._size and not self._waiting:
                self._held += 1
                return
            waiter = _Waiter()
            self._waiting.append(waiter)
        stop = abort.listen(waiter.event.set) if abort is not None else None
        waiter.event.wait()
        if stop is not None:
            stop()
        with self._lock:
            if waiter.granted:
                return
            self._waiting.remove(waiter)
        assert abort is not None
        raise abort.reason

    def release(self) -> None:
        """Frees a slot, handing it to the first waiter."""
        with self._lock:
            if self._waiting:
                waiter = self._waiting.popleft()
                waiter.granted = True
                waiter.event.set()
            else:
                self._held -= 1

    @contextmanager
    def hold(self, abort: Abort | None = None) -> Iterator[None]:
        """Holds a slot for the `with` block."""
        self.acquire(abort)
        try:
            yield
        finally:
            self.release()
