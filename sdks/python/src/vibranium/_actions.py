"""Actions: the entries of a lifecycle block or of `steps` (`call`, `test`, `script`, `command`)."""

from __future__ import annotations

from typing import Self, TypeVar

from vibranium._callback import InlineFunction, hook_ref
from vibranium._node import UNSET, Field, Valueish, ValueMap, merged
from vibranium._request import RunnableNode
from vibranium._site import capture_site


class Action(RunnableNode):
    """One entry of a lifecycle block or of `steps`."""

    _LEAD = ("id", "call", "test", "script", "command")

    def id(self, action_id: str) -> Self:
        """The action's ID, to read what it saved (`${var.<id>.…}`) or its response (`${step.<id>.…}`)."""
        return self._with("id", action_id)

    def cache(self, duration: str, verify: Action | None = None) -> Self:
        """Reuses the result across runs for a while: `cache('1h')`, with an optional verifying action."""
        return self._with("cache", {"for": duration, "verify": UNSET if verify is None else verify})

    def for_each(self, values: Valueish) -> Self:
        """Runs once per element of a list, a list-valued template, or a `file(…)`."""
        return self._with("forEach", values)

    def parallel(self, count: int) -> Self:
        """How many loop iterations run at a time."""
        return self._with("parallel", count)

    def saves(self, *names: str) -> Self:
        """The names a `script:` or `test:` action saves, for `vc check`."""
        return self._with("saves", list(names), "append")

    def cleanup(self, enabled: bool) -> Self:
        """`cleanup(False)` keeps what the call made."""
        return self._with("cleanup", enabled)


class CallAction(Action):
    """A `call:` action."""

    @property
    def written(self) -> tuple[Field, ...]:
        """The fields as written, for a test that lifts them."""
        return self._fields


class OtherAction(Action):
    """A `test:`, `script:` or `command:` action."""


A = TypeVar("A", bound=Action)


def _start(cls: type[A], key: str, value: Valueish, values: ValueMap | None = None) -> A:
    site = capture_site()
    fields = [Field(key, value, site)]
    if values:
        fields.append(Field("vars", values, site))
    return cls(fields, site)


def call(api: str, values: ValueMap | None = None, /, **more: Valueish) -> CallAction:
    """Calls an api by ID: `call('users#create', email=fake.email())`."""
    return _start(CallAction, "call", api, merged(values, more))


def reuse(test_id: str, values: ValueMap | None = None, /, **more: Valueish) -> OtherAction:
    """Runs another test as written: `reuse('shared.flows#logsIn')`."""
    return _start(OtherAction, "test", test_id, merged(values, more))


def fn(
    ref: str | InlineFunction, values: ValueMap | None = None, /, **more: Valueish
) -> OtherAction:
    """Runs a hook, `fn('hooks/seed.ts#seedProducts')`, or a Python function (tier 3, D340)."""
    return _start(OtherAction, "script", hook_ref(ref), merged(values, more))


def command(
    line: str | list[Valueish],
    *,
    dir: Valueish = UNSET,
    env: ValueMap | None = None,
    background: ValueMap | None = None,
) -> OtherAction:
    """Runs a command: a shell line, `command('make seed')`, or a program and its arguments with
    no shell, `command(['printf', '%s', '${var.name}'])`, optionally in another folder with its own
    variables (D1149). Its `exitCode`, `stdout` and `stderr` are checked with `exit_code()`,
    `stdout()` and `stderr()`. With `background={'ready': {'port': 8080}, 'within': '30s'}` it
    keeps running after the step, which waits until one `ready` of `port`, `url` or `log` holds;
    the owner's cleanup stops it."""
    if isinstance(line, str) and dir is UNSET and env is None and background is None:
        return _start(OtherAction, "command", line)
    lead: dict[str, Valueish] = {"run": line} if isinstance(line, str) else {"args": line}
    step = {
        **lead,
        "dir": dir,
        "env": UNSET if env is None else env,
        "background": UNSET if background is None else background,
    }
    return _start(OtherAction, "command", step)
