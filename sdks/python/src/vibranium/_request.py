"""The keys a request shares: vars, auth, headers, query, body, expect, save, timeout, tools,
retry, poll, repeat and loop."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import Self, TypeAlias

from vibranium._checks import CheckLike, checks
from vibranium._conversation import ToolEntry
from vibranium._node import UNSET, Node, Unset, Valueish, ValueMap, merged

Auth: TypeAlias = str | ValueMap
Retry: TypeAlias = int | ValueMap


def send(message: Valueish) -> Valueish:
    """An `exchange` step that sends a message."""
    return {"send": message}


def receive(*expected: Valueish) -> Valueish:
    """An `exchange` step that waits for one message, or several in order."""
    return {"receive": expected[0] if len(expected) == 1 else list(expected)}


def reason_until(reason: str, until: str | None = None) -> Valueish:
    """A reason on its own, or with the date it stops applying."""
    return reason if until is None else {"reason": reason, "until": until}


def sim_user(
    api: str, scenario: Valueish, *, turns: int | Unset = UNSET, stop: str | Unset = UNSET
) -> ValueMap:
    """`loop.user` (D1371): a model api playing the user from `scenario`, for at most `turns`
    messages, until it writes `stop`: `sim_user("users#customer", "You want a refund.", turns=6)`."""
    return {"api": api, "scenario": scenario, "turns": turns, "stop": stop}


def _checks_of(items: CheckLike | Sequence[CheckLike]) -> Valueish:
    if isinstance(items, Sequence):
        return checks(items)
    return checks([items])


class RequestNode(Node):
    """A node that sends a request: an api, a test, or an action."""

    def vars(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        """Vars, merged into earlier ones: `vars(email='ada@example.com')`."""
        return self._with("vars", merged(values, more), "merge")

    def auth(self, auth: Auth, vars: ValueMap | None = None) -> Self:
        """An auth by name, `auth('demoLogin')`, with vars for it, or as a map."""
        value: Valueish = {"use": auth, "vars": vars} if isinstance(auth, str) and vars else auth
        return self._with("auth", value)

    def headers(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        return self._with("headers", merged(values, more), "merge")

    def query(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        return self._with("query", merged(values, more), "merge")

    def body(self, value: Valueish) -> Self:
        return self._with("body", value)

    def expect(self, *items: CheckLike) -> Self:
        """Checks, added to earlier ones: `expect(status(200), body('$.id').exists())`."""
        return self._with("expect", checks(items), "merge")

    def save(self, values: ValueMap | None = None, /, **more: Valueish) -> Self:
        """Values to save as vars: `save(userId=body('$.id'))`."""
        return self._with("save", merged(values, more), "merge")

    def timeout(self, duration: str) -> Self:
        return self._with("timeout", duration)

    def exchange(self, items: Sequence[Valueish]) -> Self:
        """The messages of a stream or socket, from `send(…)` and `receive(…)`."""
        return self._with("exchange", list(items))

    def tools(self, values: Mapping[str, ToolEntry] | None = None, /, **more: ToolEntry) -> Self:
        """How a looped call answers the model's tools, by name (D1357): `tool_result(…)`,
        `tool_results(…)`, `tool_call('orders#cancel', vars={...})` or `tool_error(…)`; text, a
        list or `file(…)` is shorthand for `tool_result(…)`. Merged into earlier ones."""
        entries: dict[str, Valueish] = {**(values or {}), **more}  # type: ignore[dict-item]
        return self._with("tools", entries, "merge")


class RunnableNode(RequestNode):
    """A node that runs: a test or an action."""

    def retry(self, retry: Retry | None = None, /, **options: Valueish) -> Self:
        """`retry(3)`, or `retry(max=3, delay='1s')`."""
        if isinstance(retry, int) and options:
            raise TypeError("retry() takes a count or max=…, delay=…, not both")
        if retry is None and not options:
            raise TypeError("retry() needs a count, or max=… and delay=…")
        value: Valueish = retry if isinstance(retry, int) else merged(retry, options)
        return self._with("retry", value)

    def poll(
        self, *, until: CheckLike | Sequence[CheckLike], every: str, timeout: str | Unset = UNSET
    ) -> Self:
        """Repeats the request until the checks pass: `poll(until=[status(200)], every='1s', timeout='30s')`."""
        return self._with("poll", {"until": _checks_of(until), "every": every, "timeout": timeout})

    def repeat(self, times: int) -> Self:
        return self._with("repeat", times)

    def loop(
        self,
        *,
        max: int | Unset = UNSET,
        until: CheckLike | Sequence[CheckLike] | Unset = UNSET,
        user: ValueMap | Unset = UNSET,
    ) -> Self:
        """Talks with the api's model in turns, answering its tools from `tools` (D1350):
        `loop(max=8)`, `until=[...]` checks that end the conversation early, and a simulated
        `user=sim_user(...)` that answers each reply (D1371)."""
        checked: Valueish | Unset = UNSET if isinstance(until, Unset) else _checks_of(until)
        return self._with("loop", {"max": max, "until": checked, "user": user})
