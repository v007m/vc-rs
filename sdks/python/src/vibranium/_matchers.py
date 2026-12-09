"""Matchers: `is_.gt(0)`, `body('$.id').type('string')`, the `$`-keyed checks of a definition file."""

from __future__ import annotations

import re
from abc import ABC, abstractmethod
from collections.abc import Mapping, Sequence
from typing import Generic, Literal, TypeAlias, TypeVar

from vibranium._node import BuildContext, Plain, Valueish, build_value

JsonType: TypeAlias = Literal["string", "number", "integer", "boolean", "object", "array", "null"]
Format: TypeAlias = Literal["email", "uuid", "uri", "date", "dateTime", "ipv4"]

R = TypeVar("R")


class Matcher:
    """One or more operators on a value, such as `{$gt: 0}`."""

    def __init__(self, ops: Mapping[str, Valueish]) -> None:
        self._ops = dict(ops)

    def and_(self, other: Matcher) -> Matcher:
        """Both matchers' operators on the same value."""
        return Matcher({**self._ops, **other._ops})

    def __and__(self, other: Matcher) -> Matcher:
        return self.and_(other)

    def __repr__(self) -> str:
        return f"Matcher({self._ops!r})"

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Matcher) and other._ops == self._ops

    def __hash__(self) -> int:
        return hash(tuple(self._ops))

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        return build_value(self._ops, ctx)


def _op(name: str, value: Valueish) -> Matcher:
    return Matcher({f"${name}": value})


def _pattern(pattern: str | re.Pattern[str]) -> str:
    if isinstance(pattern, str):
        return pattern
    if pattern.flags & ~re.UNICODE:
        raise TypeError(f"regex flags are not supported: {pattern.pattern!r}")
    return pattern.pattern


class Matchable(ABC, Generic[R]):
    """Everything a matcher can say; a subclass decides what a matcher becomes."""

    @abstractmethod
    def _apply(self, matcher: Matcher) -> R: ...

    def matches(self, matcher: Matcher) -> R:
        return self._apply(matcher)

    def eq(self, value: Valueish) -> R:
        return self._apply(_op("eq", value))

    def ne(self, value: Valueish) -> R:
        return self._apply(_op("ne", value))

    def gt(self, value: Valueish) -> R:
        return self._apply(_op("gt", value))

    def gte(self, value: Valueish) -> R:
        return self._apply(_op("gte", value))

    def lt(self, value: Valueish) -> R:
        return self._apply(_op("lt", value))

    def lte(self, value: Valueish) -> R:
        return self._apply(_op("lte", value))

    def between(self, low: Valueish, high: Valueish) -> R:
        return self._apply(_op("between", [low, high]))

    def in_(self, values: Sequence[Valueish]) -> R:
        return self._apply(_op("in", list(values)))

    def not_in(self, values: Sequence[Valueish]) -> R:
        return self._apply(_op("notIn", list(values)))

    def type(self, json_type: JsonType) -> R:
        return self._apply(_op("type", json_type))

    def exists(self, present: bool = True) -> R:
        return self._apply(_op("exists", present))

    def empty(self, is_empty: bool = True) -> R:
        return self._apply(_op("empty", is_empty))

    def length(self, length: int | Matcher) -> R:
        return self._apply(_op("length", length))

    def contains(self, value: Valueish) -> R:
        return self._apply(_op("contains", value))

    def starts_with(self, prefix: str) -> R:
        return self._apply(_op("startsWith", prefix))

    def ends_with(self, suffix: str) -> R:
        return self._apply(_op("endsWith", suffix))

    def regex(self, pattern: str | re.Pattern[str]) -> R:
        """A regular expression in the engine's syntax; compiled flags are refused."""
        return self._apply(_op("regex", _pattern(pattern)))

    def format(self, value_format: Format) -> R:
        return self._apply(_op("format", value_format))

    def every(self, matcher: Matcher) -> R:
        return self._apply(_op("every", matcher))

    def some(self, matcher: Matcher) -> R:
        return self._apply(_op("some", matcher))

    def none(self, matcher: Matcher) -> R:
        return self._apply(_op("none", matcher))

    def not_(self, matcher: Matcher) -> R:
        return self._apply(_op("not", matcher))

    def all_of(self, *matchers: Matcher) -> R:
        return self._apply(_op("allOf", list(matchers)))

    def any_of(self, *matchers: Matcher) -> R:
        return self._apply(_op("anyOf", list(matchers)))


class _MatcherFactory(Matchable[Matcher]):
    def _apply(self, matcher: Matcher) -> Matcher:
        return matcher


is_: Matchable[Matcher] = _MatcherFactory()
"""Matchers on their own: `is_.gt(0)`, `is_.type('string').and_(is_.length(3))`."""
