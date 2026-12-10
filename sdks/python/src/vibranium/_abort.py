"""Cancelling work that runs on other threads: an `Abort` its waits and requests listen to."""

from __future__ import annotations

import threading
from collections.abc import Callable


class Cancelled(Exception):  # noqa: N818
    """The operation was cancelled before it ended."""


class Abort:
    """Set once, from any thread; listeners added before or after are each told once."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._event = threading.Event()
        self._reason: BaseException | None = None
        self._listeners: list[Callable[[], None]] = []

    @property
    def aborted(self) -> bool:
        return self._event.is_set()

    @property
    def reason(self) -> BaseException:
        """Why it was aborted; a `Cancelled` when no reason was given."""
        return self._reason if self._reason is not None else Cancelled("cancelled")

    def abort(self, reason: BaseException | None = None) -> None:
        with self._lock:
            if self._event.is_set():
                return
            self._reason = reason
            self._event.set()
            listeners, self._listeners = self._listeners, []
        for listener in listeners:
            listener()

    def raise_if_aborted(self) -> None:
        if self._event.is_set():
            raise self.reason

    def listen(self, listener: Callable[[], None]) -> Callable[[], None]:
        """Calls `listener` once it aborts (at once if it has); gives what stops listening."""
        with self._lock:
            if not self._event.is_set():
                self._listeners.append(listener)
                return lambda: self._forget(listener)
        listener()
        return lambda: None

    def _forget(self, listener: Callable[[], None]) -> None:
        with self._lock:
            if listener in self._listeners:
                self._listeners.remove(listener)

    def wait(self, timeout: float | None = None) -> bool:
        """Waits up to `timeout` seconds for it to abort; whether it has."""
        return self._event.wait(timeout)
