"""The immutable builder tree: nodes, fields and the build context that records call sites."""

from __future__ import annotations

import math
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Literal, Protocol, Self, TypeAlias, runtime_checkable

from vibranium._site import CallSite, capture_site

Plain: TypeAlias = "str | int | float | bool | list[Plain] | dict[str, Plain] | None"
NodePath: TypeAlias = tuple[str | int, ...]


class Unset:
    """The type of UNSET: a value that is left out of the file, unlike None, which is null."""

    _instance: Unset | None = None

    def __new__(cls) -> Self:
        if cls._instance is None:
            cls._instance = super().__new__(cls)
        return cls._instance  # type: ignore[return-value]

    def __repr__(self) -> str:
        return "UNSET"

    def __bool__(self) -> bool:
        return False


UNSET = Unset()


@runtime_checkable
class Buildable(Protocol):
    """A value that builds itself into plain data."""

    def __vc_build__(self, ctx: BuildContext) -> Plain: ...


Valueish: TypeAlias = "str | int | float | bool | Unset | Buildable | Sequence[Valueish] | Mapping[str, Valueish] | None"
ValueMap: TypeAlias = Mapping[str, Valueish]


class SiteMap:
    """Call sites keyed by node path."""

    def __init__(self) -> None:
        self._sites: dict[NodePath, CallSite] = {}

    def set(self, path: NodePath, site: CallSite) -> None:
        self._sites[path] = site

    def get(self, path: NodePath) -> CallSite | None:
        return self._sites.get(path)

    def nearest(self, path: NodePath) -> CallSite | None:
        """The site of the path, or of its closest ancestor that has one."""
        for end in range(len(path), -1, -1):
            site = self._sites.get(path[:end])
            if site is not None:
                return site
        return None

    def within(self, file: str) -> SiteMap:
        """Only the sites in `file`: a node a helper module built then maps to an ancestor."""
        kept = SiteMap()
        kept._sites = {path: site for path, site in self._sites.items() if site.file == file}
        return kept

    def __len__(self) -> int:
        return len(self._sites)


class CallbackNamer(Protocol):
    """Gives each inline function the ID it is written under, `callback:<id>` (D1070)."""

    def name(self, function: object, site: CallSite) -> str: ...


@dataclass(frozen=True)
class BuildContext:
    """Where in the tree a value is being built, and where inline functions get their IDs."""

    path: NodePath
    sites: SiteMap
    namer: CallbackNamer | None = None

    @property
    def callbacks(self) -> CallbackNamer:
        if self.namer is None:
            raise TypeError("this build has no place for inline functions")
        return self.namer

    def at(self, *segments: str | int) -> BuildContext:
        return BuildContext((*self.path, *segments), self.sites, self.namer)

    def record(self, site: CallSite | None) -> None:
        if site is not None:
            self.sites.set(self.path, site)


def _build_list(items: Iterable[Valueish], ctx: BuildContext) -> list[Plain]:
    kept = [item for item in items if not isinstance(item, Unset)]
    return [build_value(item, ctx.at(index)) for index, item in enumerate(kept)]


def _build_map(value: Mapping[str, Valueish], ctx: BuildContext) -> dict[str, Plain]:
    out: dict[str, Plain] = {}
    for key, item in value.items():
        if not isinstance(key, str):
            raise TypeError(f"a key must be text, not {key!r} (at {_where(ctx)})")
        if not isinstance(item, Unset):
            out[key] = build_value(item, ctx.at(key))
    return out


def _where(ctx: BuildContext) -> str:
    return ".".join(str(segment) for segment in ctx.path) or "the root"


def build_value(value: Valueish, ctx: BuildContext) -> Plain:
    """Build a value into plain data, recording call sites on the way."""
    if value is None or isinstance(value, Unset):
        return None
    if isinstance(value, bool | int | str):
        return value
    if isinstance(value, float):
        if not math.isfinite(value):
            raise TypeError(f"{value} has no YAML form (at {_where(ctx)})")
        return value
    if isinstance(value, Buildable):
        return value.__vc_build__(ctx)
    if isinstance(value, Mapping):
        return _build_map(value, ctx)
    if isinstance(value, Sequence):
        return _build_list(value, ctx)
    raise TypeError(f"{type(value).__name__} has no YAML form (at {_where(ctx)})")


Combine: TypeAlias = Literal["replace", "append", "merge"]


@runtime_checkable
class Mergeable(Protocol):
    """A value that merges a later value into itself."""

    def merge_with(self, next_value: Valueish) -> Valueish: ...


def _is_list(value: object) -> bool:
    return isinstance(value, list | tuple)


def _combine(old: Valueish, value: Valueish, how: Combine) -> Valueish:
    if how == "append" and _is_list(old) and _is_list(value):
        return (*old, *value)  # type: ignore[misc]
    if how != "merge":
        return value
    if isinstance(old, Mapping) and isinstance(value, Mapping):
        return {**old, **value}
    if isinstance(old, Mergeable):
        return old.merge_with(value)
    return value


@dataclass(frozen=True)
class Field:
    """One key of a node, with the call site that set it."""

    key: str
    value: Valueish
    site: CallSite


Entry: TypeAlias = tuple[str, Valueish, Combine]


def merged(mapping: ValueMap | None, extra: ValueMap) -> dict[str, Valueish]:
    """A positional mapping and keyword values as one map; the keywords win."""
    return {**(mapping or {}), **extra}


class Node:
    """An immutable, ordered list of fields; every setter returns a new node."""

    _LEAD: tuple[str, ...] = ("id", "name")

    def __init__(self, fields: Sequence[Field], site: CallSite) -> None:
        self._fields = tuple(fields)
        self._site = site

    @property
    def site(self) -> CallSite:
        """Where the node was started."""
        return self._site

    def _with(self, key: str, value: Valueish, how: Combine = "replace") -> Self:
        return self._with_all([(key, value, how)], capture_site())

    def _with_all(self, entries: Iterable[Entry], site: CallSite) -> Self:
        fields = list(self._fields)
        for key, value, how in entries:
            at = next((i for i, field in enumerate(fields) if field.key == key), -1)
            old = fields[at].value if at >= 0 else UNSET
            field = Field(key, _combine(old, value, how), site)
            if at < 0:
                fields.append(field)
            else:
                fields[at] = field
        return self._copy(fields)

    def _copy(self, fields: Sequence[Field]) -> Self:
        return type(self)(fields, self._site)

    def raw(self, keys: ValueMap | None = None, /, **more: Valueish) -> Self:
        """Set keys as written, for anything the builders have no method for."""
        values = merged(keys, more)
        return self._with_all([(k, v, "replace") for k, v in values.items()], capture_site())

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        ctx.record(self._site)
        lead = [f for k in self._LEAD for f in self._fields if f.key == k]
        rest = [f for f in self._fields if f.key not in self._LEAD]
        out: dict[str, Plain] = {}
        for field in (*lead, *rest):
            if isinstance(field.value, Unset):
                continue
            at = ctx.at(field.key)
            at.record(field.site)
            out[field.key] = build_value(field.value, at)
        return out
