"""Where Python code tests go as YAML (D335, D1081), and the file IDs those paths give (D139)."""

from __future__ import annotations

import os
import re
from pathlib import Path

from vibranium._site import CallSite

BUILD_ROOT = ".vibranium/build/py/"
"""Where `python -m vibranium build` writes Python code tests as YAML, mirroring their source paths."""

_CODE_SUFFIX = re.compile(r"\.py$")
_VC_MARK = re.compile(r"\.vc$")
_PYTEST_NAME = re.compile(r"^test_|_test$")
_BUILD_PREFIX = re.compile(r"^\.vibranium/build/(?:ts|py)/")
_KIND_FOLDER = re.compile(r"^(?:services|load)/")
_WINDOWS_ROOT = re.compile(r"^(?:[A-Za-z]:|//)")


def project_path(root: str | Path, path: str | Path) -> str:
    """The path as one POSIX path relative to the project root; an error when it lies outside.

    Backslashes read as `/`, and `.` and `..` are resolved against the root, so every spelling
    of a file gives the same overlay key.
    """
    slashed = str(path).replace("\\", "/")
    rel = ".."
    if not (os.sep == "/" and _WINDOWS_ROOT.match(slashed)):
        base = os.path.abspath(root)
        full = os.path.normpath(os.path.join(base, slashed))
        try:
            rel = os.path.relpath(full, base).replace(os.sep, "/")
        except ValueError:
            rel = ".."
    if rel in {"", ".", ".."} or rel.startswith("../") or _WINDOWS_ROOT.match(rel):
        raise ValueError(
            f"{path} is not inside the project at {root}: "
            "give add() a source path under the project root"
        )
    return rel


def site_source(site: CallSite) -> str:
    """The module a builder was called from; code with no module file is an error."""
    if Path(site.file).is_absolute():
        return site.file
    raise ValueError(
        f"could not tell which module built this file (the stack names {site.file}, as in a REPL "
        "or exec'd code): pass its path with add(file, source=…)"
    )


def overlay_path(source: str, kind: str) -> str:
    """The overlay path of a code module's file: `services/users/test_crud.py` is `.vibranium/build/py/services/users/crud.test.yaml`.

    A pytest `test_` prefix or `_test` suffix is dropped with the `.py` and a `.vc` on either side
    of it (`crud_test.vc.py`, `crud.vc_test.py`), as the TypeScript SDK drops `.test` and `.spec`,
    so the file ID is the one a YAML file there has.
    """
    if not _CODE_SUFFIX.search(source):
        raise ValueError(
            f"{source} is not a Python module (.py): give add() the path of the module that builds the file"
        )
    folder, _, name = _CODE_SUFFIX.sub("", source).rpartition("/")
    name = _VC_MARK.sub("", name)
    name = _VC_MARK.sub("", _PYTEST_NAME.sub("", name)) or name
    return f"{BUILD_ROOT}{folder + '/' if folder else ''}{name}.{kind}.yaml"


def file_id(path: str, kind: str) -> str:
    """A definition file's ID from its project path: the build prefix, `services/` or `load/` and the suffix dropped."""
    rest = _BUILD_PREFIX.sub("", path)
    rest = _KIND_FOLDER.sub("", rest)
    rest = re.sub(rf"\.{re.escape(kind)}\.(?:yaml|json)$", "", rest)
    words = rest.split("/")
    if kind == "api" and len(words) > 1 and words[-1] == words[-2]:
        words.pop()
    return ".".join(words)
