"""What the modules `vc sdk generate --lang py` writes import (D1078); not for hand-written code."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from typing import TypeVar

from vibranium._actions import CallAction, call
from vibranium._node import UNSET, Unset, Valueish

__all__ = ["UNSET", "Unset", "Valueish", "api_call", "hooks"]

K = TypeVar("K", bound=str)


def api_call(api: str, /, **values: Valueish) -> CallAction:
    """A `call` action of `api` with the vars that were given; `UNSET` ones are left out."""
    given = {name: value for name, value in values.items() if not isinstance(value, Unset)}
    return call(api, given)


def hooks(names: Mapping[K, str]) -> Callable[[K], str]:
    """A function from a hook's name to its reference, `hook('checkTotal')`; an unknown name raises.

    Keyed by the generated `HookName`, the function takes only those names."""

    def hook(name: K) -> str:
        ref = names.get(name)
        if ref is None:
            raise KeyError(f"no hook is named {name}")
        return ref

    return hook
