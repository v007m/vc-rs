"""Compiler diagnostics, mapped back to the Python builder calls that wrote their nodes (D1061)."""

from __future__ import annotations

import os
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Literal, TypeAlias

from vibranium._site import CallSite
from vibranium._sourcemap import SourceMap
from vibranium.engine.v1 import engine_pb2 as pb

Severity: TypeAlias = Literal["error", "warning", "info"]
Overlays: TypeAlias = Mapping[str, SourceMap]
"""The source maps of the overlays one compile sent, by overlay path."""

_SEVERITY: dict[int, Severity] = {
    pb.SEVERITY_ERROR: "error",
    pb.SEVERITY_WARNING: "warning",
    pb.SEVERITY_INFO: "info",
}


@dataclass(frozen=True)
class Location:
    """A place in a file, 1-based."""

    file: str
    line: int
    column: int


@dataclass(frozen=True)
class TextEdit:
    """One change to a file's text, by byte offsets, in the file the engine compiled."""

    file: str
    start: int
    end: int
    new_text: str


@dataclass(frozen=True)
class Fix:
    title: str
    certain: bool
    """Safe to apply without asking, as `vc check --fix` would."""
    edits: tuple[TextEdit, ...]


@dataclass(frozen=True)
class Label:
    """A note on another place the diagnostic involves."""

    text: str
    at: Location | None = None
    site: CallSite | None = None
    """The builder call that wrote that place, when it is in a code file."""


@dataclass(frozen=True)
class Diagnostic:
    """A compiler diagnostic, with the code, help and fixes `vc check` gives.

    `at` is where the engine reported it (a YAML file on disk, or the overlay a builder wrote);
    `site` is the builder call that wrote the node `at` points to.
    """

    code: str
    severity: Severity
    message: str
    at: Location | None
    site: CallSite | None
    text: str
    secondary: tuple[Label, ...]
    notes: tuple[str, ...]
    help: tuple[str, ...]
    fixes: tuple[Fix, ...]


def _label(label: pb.Label, overlays: Overlays) -> Label:
    span = label.span
    if not span.file:
        return Label(label.text)
    at = Location(span.file, span.start_line or 1, span.start_column or 1)
    source = overlays.get(span.file)
    site = source.site_at(at.line, at.column) if source is not None else None
    return Label(label.text, at, site)


def _fix(fix: pb.Fix) -> Fix:
    edits = tuple(TextEdit(e.file, e.start, e.end, e.new_text) for e in fix.edits)
    return Fix(fix.title, fix.certain, edits)


def map_diagnostic(diagnostic: pb.Diagnostic, overlays: Overlays) -> Diagnostic:
    """A diagnostic from the engine, mapped back to the builder calls that wrote its nodes."""
    primary = _label(diagnostic.primary, overlays)
    return Diagnostic(
        code=diagnostic.code,
        severity=_SEVERITY.get(diagnostic.severity, "error"),
        message=diagnostic.message,
        at=primary.at,
        site=primary.site,
        text=primary.text,
        secondary=tuple(_label(item, overlays) for item in diagnostic.secondary),
        notes=tuple(diagnostic.notes),
        help=tuple(diagnostic.help),
        fixes=tuple(_fix(item) for item in diagnostic.fixes),
    )


def _place(file: str, line: int, column: int, start: str | None) -> str:
    """A path relative to `start` (the working directory) when under it; engine spans are project paths."""
    if os.path.isabs(file):
        try:
            near = os.path.relpath(file, start)
        except ValueError:
            near = ""
        if near and not near.startswith("..") and not os.path.isabs(near):
            file = near.replace(os.sep, "/")
    return f"{file}:{line}:{column}"


def _where(item: CallSite | Location, start: str | None) -> str:
    return _place(item.file, item.line, item.column, start)


def format_diagnostic(diagnostic: Diagnostic, start: str | None = None) -> str:
    """`vc check`'s layout: the code and message, where, then its labels, notes and help.

    Paths are relative to `start` when under it, the working directory when absent.
    """
    lines = [f"{diagnostic.severity}[{diagnostic.code}]: {diagnostic.message}"]
    if diagnostic.site is not None:
        lines.append(f"  --> {_where(diagnostic.site, start)}")
    if diagnostic.at is not None:
        at = _where(diagnostic.at, start)
        lines.append(f"  (in {at})" if diagnostic.site is not None else f"  --> {at}")
    if diagnostic.text:
        lines.append(f"   = {diagnostic.text}")
    for label in diagnostic.secondary:
        where = label.site or label.at
        lines.append(f"   = {_where(where, start) + ': ' if where else ''}{label.text}")
    lines += [f"   = note: {note}" for note in diagnostic.notes]
    lines += [f"   = help: {help_}" for help_ in diagnostic.help]
    lines += [f"   = fix: {fix.title}" for fix in diagnostic.fixes]
    return "\n".join(lines)


class CompileError(Exception):
    """A compile with errors: the program was not built."""

    def __init__(self, diagnostics: Sequence[Diagnostic]) -> None:
        self.diagnostics = tuple(diagnostics)
        errors = [item for item in diagnostics if item.severity == "error"]
        plural = "" if len(errors) == 1 else "s"
        body = "\n\n".join(format_diagnostic(item) for item in errors)
        super().__init__(f"the project has {len(errors)} error{plural}:\n{body}")
