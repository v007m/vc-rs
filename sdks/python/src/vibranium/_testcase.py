"""One test of a `*.test.yaml` file."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Literal, Self, Unpack, cast

from vibranium._actions import Action, CallAction
from vibranium._checks import CheckLike, checks
from vibranium._node import Entry, Field, Valueish, ValueMap, merged
from vibranium._request import RunnableNode, reason_until
from vibranium._site import capture_site
from vibranium._summary import Scalar, Summary

ACTION_ONLY = ("id", "cleanup", "cache", "forEach", "parallel", "saves")
"""Keys a `call` action has that a test with `call` does not."""

_DEFAULT_KEYS = ("auth", "headers", "query", "expect")


class TestBuilder(RunnableNode):
    """One test of a `*.test.yaml` file."""

    __test__ = False

    def tags(self, *tags: str) -> Self:
        """Tags, added to the file's; later calls add more."""
        return self._with("tags", list(tags), "append")

    def before(self, *actions: Action) -> Self:
        """Actions run before this test; later calls add more."""
        return self._with("before", list(actions), "append")

    def after(self, *actions: Action) -> Self:
        return self._with("after", list(actions), "append")

    def call(
        self, api: str | CallAction, values: ValueMap | None = None, /, **more: Valueish
    ) -> Self:
        """The api the test calls: `call('users#get', userId=…)`, or a `call(…)` action whose keys become the test's."""
        extra = merged(values, more)
        tail: list[Entry] = [("vars", extra, "merge")] if extra else []
        if isinstance(api, str):
            return self._with_all([("call", api, "replace"), *tail], capture_site())
        bad = [f.key for f in api.written if f.key in ACTION_ONLY]
        if bad:
            raise TypeError(
                f"a test's call cannot take {', '.join(bad)}; use before(…) or steps(…)"
            )
        lifted: list[Entry] = [(f.key, f.value, "replace") for f in api.written]
        return self._with_all([*lifted, *tail], capture_site())

    def steps(self, *actions: Action) -> Self:
        """Several actions in order, instead of `call`; later calls add more."""
        return self._with("steps", list(actions), "append")

    def defaults(self, **defaults: Valueish | Sequence[CheckLike]) -> Self:
        """What every `call` step starts from (only with `steps`): auth, headers, query, expect."""
        unknown = [key for key in defaults if key not in _DEFAULT_KEYS]
        if unknown:
            raise TypeError(
                f"defaults() takes {', '.join(_DEFAULT_KEYS)}, not {', '.join(unknown)}"
            )
        value: dict[str, Valueish] = {k: v for k, v in defaults.items() if k != "expect"}  # type: ignore[misc]
        if "expect" in defaults:
            value["expect"] = checks(defaults["expect"])  # type: ignore[arg-type]
        return self._with("defaults", value)

    def examples(self, rows: Sequence[ValueMap] | Valueish) -> Self:
        """One instance per row: a list of maps, `file('…')`, or a template giving a list."""
        return self._with("examples", rows)

    def skip(self, reason: str, until: str | None = None) -> Self:
        """Skips the test, with a reason, until a date (`YYYY-MM-DD`) if given."""
        return self._with("skip", reason_until(reason, until))

    def allow_failure(self, reason: str | Literal[False], until: str | None = None) -> Self:
        """Runs the test, but a failure does not fail the run; `False` takes back the file's."""
        return self._with("allowFailure", False if reason is False else reason_until(reason, until))

    def reuse_only(self, only: bool = True) -> Self:
        """Runs only when another test reuses it with `reuse(…)`."""
        return self._with("reuseOnly", only)

    def matrix(self, **values: Sequence[Scalar]) -> Self:
        """One instance per cell: `matrix(model=['gpt-6', 'o3'])`, crossed with the rows (D1314)."""
        return self._with("matrix", {name: list(cell) for name, cell in values.items()}, "merge")

    def summary(self, **summary: Unpack[Summary]) -> Self:
        """Run-level reducers over the test's scores and calls (D1300), as YAML writes them:
        `summary(scores={"grounded": {"passRate": is_.gte("90%"), "ci": 95}}, p95=is_.lt("2s"))`.
        """
        return self._with("summary", cast("ValueMap", dict(summary)))


def test(test_id: str, name: str | None = None) -> TestBuilder:
    """A test: `test('getsCreatedUser', 'Gets a created user').call('users#get')`."""
    site = capture_site()
    fields = [Field("id", test_id, site)]
    if name is not None:
        fields.append(Field("name", name, site))
    return TestBuilder(fields, site)


test.__test__ = False  # type: ignore[attr-defined]
