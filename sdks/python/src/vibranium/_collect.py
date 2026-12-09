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
from vibranium._paths import project_path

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


def _module_name(root: Path, path: str) -> str:
    """The name pytest imports the module by: its dotted path from its base folder (see
    `_base_folder`), so a module pytest imports later is this one; a private name when that path
    is no dotted name."""
    module = root / path
    words = module.with_suffix("").relative_to(_base_folder(module)).parts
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
    name = _module_name(root, path)
    loaded = sys.modules.get(name)
    if loaded is not None and _file_of(loaded) != (root / path).resolve():
        name = _private_name(path)
        loaded = sys.modules.get(name)
    if loaded is not None and _file_of(loaded) == (root / path).resolve():
        return loaded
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


def _modules_by_file() -> dict[str, ModuleType]:
    found: dict[str, ModuleType] = {}
    for module in list(sys.modules.values()):
        file = _file_of(module) if isinstance(module, ModuleType) else None
        if file is not None:
            found.setdefault(str(file), module)
    return found


def _source_of(
    root: Path, builder: FileBuilder, holder: str, modules: dict[str, ModuleType]
) -> str:
    """The module a builder belongs to: where it was made when that module holds it, else `holder`."""
    maker = modules.get(builder.site.file)
    if maker is not None and holds(maker, builder):
        try:
            return project_path(root, builder.site.file)
        except ValueError:
            return holder
    return holder


def load_builders(root: Path) -> list[tuple[str, FileBuilder]]:
    """Every file builder the code test modules under `root` hold, each once, with its source
    module's project path (D1113); a module another module imported already is not run again."""
    held: list[tuple[str, FileBuilder]] = []
    with importable(root):
        for path in find_modules(root):
            held += [(path, item) for item in builders_of(load_module(root, path))]
    modules = _modules_by_file()
    found: dict[int, tuple[str, FileBuilder]] = {}
    for holder, builder in held:
        found.setdefault(id(builder), (_source_of(root, builder, holder, modules), builder))
    return list(found.values())
