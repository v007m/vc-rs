"""Call sites: where in the user's code a builder call was made (D1061)."""

from __future__ import annotations

import os
import sys
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
from types import FrameType

_SDK_DIR = str(Path(__file__).resolve().parent) + os.sep


@dataclass(frozen=True)
class CallSite:
    """A position in a source file; line and column count from 1."""

    file: str
    line: int
    column: int


UNKNOWN = CallSite("<unknown>", 0, 0)


def _column(frame: FrameType) -> int:
    positions = list(frame.f_code.co_positions())
    index = frame.f_lasti // 2
    if 0 <= index < len(positions):
        column = positions[index][2]
        if column is not None:
            return column + 1
    return 1


@lru_cache(maxsize=512)
def _resolved(filename: str) -> str:
    if filename.startswith("<"):
        return filename
    return str(Path(filename).resolve())


def site_of(frame: FrameType) -> CallSite:
    """The call site a frame is at."""
    return CallSite(_resolved(frame.f_code.co_filename), frame.f_lineno, _column(frame))


def _outside_sdk(filename: str) -> bool:
    return not _resolved(filename).startswith(_SDK_DIR)


def capture_site() -> CallSite:
    """The first frame on the stack outside this package and the generated `vc_gen` modules."""
    frame: FrameType | None = sys._getframe(1)
    while frame is not None:
        generated = frame.f_globals.get("__vibranium_generated__") is True
        if not generated and _outside_sdk(frame.f_code.co_filename):
            return site_of(frame)
        frame = frame.f_back
    return UNKNOWN


def format_site(site: CallSite, root: str | None = None) -> str:
    """`file:line:column`, with the file relative to root when it is inside it."""
    file = site.file
    if root:
        prefix = root if root.endswith(("/", os.sep)) else root + os.sep
        if file.startswith(prefix):
            file = file[len(prefix) :].replace(os.sep, "/")
    return f"{file}:{site.line}:{site.column}"
