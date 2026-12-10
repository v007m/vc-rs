"""Inline callbacks (tier 3, D340): Python functions the engine calls back through `callback.invoke`."""

from __future__ import annotations

import asyncio
import inspect
import math
import threading
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Any, TypeAlias

from vibranium._node import BuildContext, Plain
from vibranium._site import CallSite, capture_site

Json: TypeAlias = "str | int | float | bool | list[Json] | dict[str, Json] | None"
InlineFunction: TypeAlias = Callable[..., Any]


@dataclass(frozen=True)
class CallbackContext:
    """What an inline callback may take beside its input."""

    cancelled: threading.Event = field(default_factory=threading.Event)
    """Set when vc gives up on the callback: its wait ran out (V5116) or the run was cancelled."""


class Callback:
    """An inline function where a hook reference goes; it is written as `callback:<id>` (D1070)."""

    def __init__(self, function: InlineFunction, site: CallSite) -> None:
        self.function = function
        self.site = site

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        ctx.record(self.site)
        return f"callback:{ctx.callbacks.name(self.function, self.site)}"


def hook_ref(ref: str | InlineFunction) -> str | Callback:
    """A hook reference as written, or an inline function made into a `Callback`."""
    if isinstance(ref, str):
        return ref
    if not callable(ref):
        raise TypeError(f"{ref!r} is neither a hook reference nor a function")
    return Callback(ref, capture_site())


def _takes_context(function: InlineFunction) -> bool:
    try:
        params = inspect.signature(function).parameters.values()
    except (TypeError, ValueError):
        return False
    positional = [p for p in params if p.kind in (p.POSITIONAL_ONLY, p.POSITIONAL_OR_KEYWORD)]
    return len(positional) >= 2 or any(p.kind is p.VAR_POSITIONAL for p in params)


@dataclass(frozen=True)
class CallbackEntry:
    """One registered callback: its ID, the function, and the builder call that took it."""

    id: str
    function: InlineFunction
    site: CallSite
    with_context: bool


CallbackErrorListener: TypeAlias = Callable[[BaseException, CallbackEntry], None]


def _where(path: str) -> str:
    return f" at {path}" if path else ""


def check_json(value: object, path: str = "") -> None:
    """Raise unless the value is JSON as it is, with nothing dropped or changed."""
    if value is None or isinstance(value, str | bool | int):
        return
    if isinstance(value, float):
        if not math.isfinite(value):
            raise TypeError(f"a callback returned {value}{_where(path)}, which is not JSON")
        return
    if isinstance(value, Mapping):
        for key, item in value.items():
            if not isinstance(key, str):
                raise TypeError(
                    f"a callback returned the key {key!r}{_where(path)}, which is not JSON"
                )
            check_json(item, f"{path}.{key}" if path else key)
        return
    if isinstance(value, Sequence) and not isinstance(value, bytes | bytearray):
        for index, item in enumerate(value):
            check_json(item, f"{path}[{index}]")
        return
    kind = type(value).__name__
    raise TypeError(f"a callback returned a {kind}{_where(path)}, which is not JSON")


class CallbackRegistry:
    """A project's inline functions, each under an ID (`cb1`, `cb2`, …) that stays the same for the same function."""

    def __init__(self, on_error: CallbackErrorListener | None = None) -> None:
        self._ids: dict[int, str] = {}
        self._entries: dict[str, CallbackEntry] = {}
        self._keep: list[InlineFunction] = []
        self._lock = threading.Lock()
        self._on_error = on_error

    def name(self, function: object, site: CallSite) -> str:
        if not callable(function):
            raise TypeError(f"{function!r} is not a function")
        with self._lock:
            known = self._ids.get(id(function))
            if known is not None:
                return known
            callback_id = f"cb{len(self._entries) + 1}"
            self._ids[id(function)] = callback_id
            self._keep.append(function)
            entry = CallbackEntry(callback_id, function, site, _takes_context(function))
            self._entries[callback_id] = entry
            return callback_id

    def get(self, callback_id: str) -> CallbackEntry | None:
        return self._entries.get(callback_id)

    def __len__(self) -> int:
        return len(self._entries)

    def invoke(self, params: object, cancelled: threading.Event) -> Json:
        """Run the callback `params['id']` names with `params['input']`, as `callback.invoke` asks."""
        found = params.get("id") if isinstance(params, Mapping) else None
        entry = self._entries.get(found) if isinstance(found, str) else None
        if entry is None:
            raise LookupError(f"this project has no inline callback {found}")
        payload = params.get("input") if isinstance(params, Mapping) else None
        try:
            args = (payload, CallbackContext(cancelled)) if entry.with_context else (payload,)
            value = entry.function(*args)
            if inspect.isawaitable(value):
                value = asyncio.run(_awaited(value))
            check_json(value)
        except Exception as error:
            if self._on_error is not None:
                self._on_error(error, entry)
            raise
        return value  # type: ignore[no-any-return]


async def _awaited(value: Any) -> Any:  # noqa: ANN401
    return await value
