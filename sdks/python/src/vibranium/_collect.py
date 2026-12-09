"""Finding and loading the Python code test modules of a project (D335)."""

from __future__ import annotations

import importlib.util
import os
import re
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from types import ModuleType

from vibranium._files import FileBuilder

CODE_TEST = re.compile(r"^(?:test_.*|.*_test|.*\.vc)\.py$")
"""A code test module, as pytest names them (`test_*.py`, `*_test.py`) or `*.vc.py`."""

_SKIPPED = {"node_modules", "__pycache__", "site-packages"}


def _skipped(folder: Path) -> bool:
    """Hidden folders (`.git`, `.venv`, `.vibranium`), dependencies, and any virtual environment."""
    name = folder.name
    return name.startswith(".") or name in _SKIPPED or (folder / "pyvenv.cfg").exists()


def find_modules(root: Path) -> list[str]:
    """The code test modules under `root`, as sorted project paths."""
    found: list[str] = []
    for folder, folders, files in os.walk(root):
        here = Path(folder)
        folders[:] = sorted(name for name in folders if not _skipped(here / name))
        for name in files:
            if CODE_TEST.match(name) and (here / name).is_file():
                found.append((here / name).relative_to(root).as_posix())
    return sorted(found)


def _module_name(path: str) -> str:
    """The dotted name the module imports as, or a private one when its path is no dotted name."""
    words = path.removesuffix(".py").split("/")
    if all(word.isidentifier() for word in words):
        return ".".join(words)
    return _private_name(path)


def _private_name(path: str) -> str:
    """A name no project module has, for a module whose dotted name is taken or impossible."""
    return "_vibranium_build." + re.sub(r"\W", "_", path.removesuffix(".py"))


def _file_of(module: ModuleType) -> Path | None:
    file = getattr(module, "__file__", None)
    return Path(file).resolve() if isinstance(file, str) else None


def load_module(root: Path, path: str) -> ModuleType:
    """Imports a module by its project path, reusing it when another module imported it first."""
    name = _module_name(path)
    loaded = sys.modules.get(name)
    if loaded is not None and _file_of(loaded) == (root / path).resolve():
        return loaded
    if loaded is not None:
        name = _private_name(path)
    spec = importlib.util.spec_from_file_location(name, root / path)
    if spec is None or spec.loader is None:
        raise ImportError(f"could not load {path} as a Python module")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    try:
        with importable(_base_folder(root / path)):
            spec.loader.exec_module(module)
    except BaseException:
        sys.modules.pop(name, None)
        raise
    return module


def _base_folder(module: Path) -> Path:
    """The first folder above a module that is no package, which pytest puts on `sys.path` for it."""
    folder = module.parent
    while (folder / "__init__.py").exists() and folder.parent != folder:
        folder = folder.parent
    return folder


def holds(module: ModuleType, builder: FileBuilder) -> bool:
    """Whether the module holds this very builder at its top level."""
    return any(value is builder for value in vars(module).values())


def builders_of(module: ModuleType) -> list[FileBuilder]:
    """The file builders a module holds at its top level, each once, in definition order."""
    seen: dict[int, FileBuilder] = {}
    for value in vars(module).values():
        if isinstance(value, FileBuilder):
            seen.setdefault(id(value), value)
    return list(seen.values())


@contextmanager
def importable(root: Path) -> Iterator[None]:
    """A folder first on `sys.path` while the block runs, as pytest puts a test's folder there."""
    entry = str(root)
    sys.path.insert(0, entry)
    try:
        yield
    finally:
        if entry in sys.path:
            sys.path.remove(entry)
