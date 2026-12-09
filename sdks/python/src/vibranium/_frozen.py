"""Values the build freezes: calls that look random or time-based, made while the tests load (D341)."""

from __future__ import annotations

import datetime
import os
import random
import secrets
import sys
import time
import uuid
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass
from types import CodeType, FrameType

from vibranium._site import CallSite, site_of


@dataclass(frozen=True)
class FrozenValue:
    """A call whose value the build writes as it was: `uuid4()`, `datetime.now()`, `random.randint()`."""

    call: str
    site: CallSite
    """The first frame in the project's own code that led to it."""


_BUILTINS: dict[object, str] = {
    time.time: "time.time()",
    time.time_ns: "time.time_ns()",
    os.urandom: "os.urandom()",
}
_METHODS: dict[tuple[object, str], str] = {
    (datetime.datetime, "now"): "datetime.now()",
    (datetime.datetime, "utcnow"): "datetime.utcnow()",
    (datetime.datetime, "today"): "datetime.today()",
    (datetime.date, "today"): "date.today()",
}
_RANDOM_METHODS = {"random": "random.random()", "getrandbits": "random.getrandbits()"}


def _code(function: object) -> CodeType:
    code: CodeType = getattr(getattr(function, "__func__", function), "__code__")  # noqa: B009
    return code


_FUNCTIONS: dict[CodeType, str] = {
    _code(uuid.uuid1): "uuid1()",
    _code(uuid.uuid4): "uuid4()",
    **{
        _code(getattr(random.Random, name)): f"random.{name}()"
        for name in ("randint", "randrange", "choice", "choices", "shuffle", "sample", "uniform")
    },
    **{
        _code(getattr(secrets, name)): f"secrets.{name}()"
        for name in ("token_bytes", "token_hex", "token_urlsafe", "randbelow")
    },
}


def _builtin_call(function: object) -> str | None:
    """The name of a watched C function or method, if `function` is one."""
    name = _BUILTINS.get(function) if isinstance(function, type(time.time)) else None
    if name is not None:
        return name
    owner = getattr(function, "__self__", None)
    method = getattr(function, "__name__", "")
    if isinstance(owner, random.Random):
        return _RANDOM_METHODS.get(method)
    if isinstance(owner, type):
        return _METHODS.get((owner, method))
    return None


class _Watcher:
    """A profile function noting watched calls once per call site the `keep` check accepts."""

    def __init__(self, keep: Callable[[str], bool]) -> None:
        self._keep = keep
        self.found: dict[tuple[str, CallSite], FrozenValue] = {}

    def __call__(self, frame: FrameType, event: str, arg: object) -> None:
        if event == "c_call":
            self._note(_builtin_call(arg), frame)
        elif event == "call":
            name = _FUNCTIONS.get(frame.f_code)
            if name is not None and frame.f_back is not None:
                self._note(name, frame.f_back)

    def _note(self, call: str | None, frame: FrameType) -> None:
        if call is None:
            return
        outer: FrameType | None = frame
        while outer is not None:
            if outer.f_code in _FUNCTIONS:
                return  # a watched function made this call; that call is the one noted
            if self._keep(outer.f_code.co_filename):
                site = site_of(outer)
                self.found.setdefault((call, site), FrozenValue(call, site))
                return
            outer = outer.f_back


@contextmanager
def watch_frozen(keep: Callable[[str], bool]) -> Iterator[list[FrozenValue]]:
    """Notes each watched call that a frame in a file `keep` accepts led to, while the block runs.

    The list it gives is filled when the block ends, in the order the calls were first made.
    """
    watcher = _Watcher(keep)
    found: list[FrozenValue] = []
    previous = sys.getprofile()
    sys.setprofile(watcher)
    try:
        yield found
    finally:
        sys.setprofile(previous)
        found.extend(watcher.found.values())
