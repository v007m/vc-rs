"""`python -m vibranium build`: the Python code tests written as YAML to `.vibranium/build/py/` (D335, D1080)."""

from __future__ import annotations

import os
import shutil
import sys
import traceback
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from types import ModuleType
from typing import TypedDict, Unpack

from vibranium._collect import builders_of, find_modules, holds, importable, load_module
from vibranium._diagnostics import CompileError, Diagnostic, format_diagnostic
from vibranium._files import FileBuilder
from vibranium._frozen import FrozenValue, watch_frozen
from vibranium._paths import BUILD_ROOT, project_path
from vibranium._project import Project
from vibranium._results import ExportResult, RunnerOnly
from vibranium._site import _SDK_DIR, format_site
from vibranium._sourcemap import map_json, map_lines
from vibranium._yamlload import load_yaml

BUILT = 0
RUNNER_ONLY = 1
FAILED = 2
"""`vc build`'s exit codes for an SDK build (D335)."""

Print = Callable[[str], None]


class BuildOptions(TypedDict, total=False):
    root: str | Path
    """The project root; the working folder when absent."""
    portable: bool
    """Exit 1 when a test runs only in the test runner (D1075)."""
    env: Mapping[str, str]
    """The sidecar's environment; the process's when absent."""
    print: Print
    """Where the build's report goes, a line at a time; stderr when absent."""


@dataclass(frozen=True)
class BuildResult:
    exit: int
    """0 built, 1 runner-only tests under `portable`, 2 the build failed."""
    written: tuple[str, ...] = ()
    """The paths written, build files and their maps, relative to the root."""
    runner_only: tuple[RunnerOnly, ...] = ()
    frozen: tuple[FrozenValue, ...] = ()


@dataclass
class _Loaded:
    builders: list[tuple[str, FileBuilder]] = field(default_factory=list)
    frozen: list[FrozenValue] = field(default_factory=list)


def _stderr(line: str) -> None:
    print(line, file=sys.stderr)


def _own_code(root: Path) -> Callable[[str], bool]:
    """A file in the project's own code, not in a dependency or this SDK."""
    prefix = os.path.join(str(root), "")

    def keep(filename: str) -> bool:
        full = str(Path(filename).resolve()) if not filename.startswith("<") else filename
        own = full.startswith(prefix) and not full.startswith(_SDK_DIR)
        return own and "site-packages" not in full and "node_modules" not in full

    return keep


def _modules_by_file() -> dict[str, ModuleType]:
    found: dict[str, ModuleType] = {}
    for module in list(sys.modules.values()):
        file = getattr(module, "__file__", None)
        if isinstance(file, str):
            found.setdefault(str(Path(file).resolve()), module)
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


def _load(root: Path) -> _Loaded:
    loaded = _Loaded()
    held: list[tuple[str, FileBuilder]] = []
    with importable(root), watch_frozen(_own_code(root)) as frozen:
        for path in find_modules(root):
            held += [(path, item) for item in builders_of(load_module(root, path))]
    loaded.frozen = frozen
    modules = _modules_by_file()
    seen: set[int] = set()
    for holder, builder in held:
        if id(builder) not in seen:
            seen.add(id(builder))
            loaded.builders.append((_source_of(root, builder, holder, modules), builder))
    return loaded


def _in_code(diagnostics: Sequence[Diagnostic]) -> list[Diagnostic]:
    """The diagnostics in the code files, which are this build's to report."""
    return [
        item
        for item in diagnostics
        if item.site is not None or (item.at is not None and item.at.file.startswith(BUILD_ROOT))
    ]


def _build_path(path: str) -> str:
    """A path the export gave, checked to lie in the build folder."""
    words = path.split("/")
    if not path.startswith(BUILD_ROOT) or ".." in words or "" in words or "\\" in path:
        raise ValueError(f"vc exported {path}, which is not under {BUILD_ROOT}")
    return path


def _write(root: Path, p: Project, files: Mapping[str, str]) -> tuple[str, ...]:
    written: list[str] = []
    added = p.added
    for path in sorted(files):
        text = files[path]
        target = root / _build_path(path)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(text.encode())
        written.append(path)
        item = added.get(path)
        if item is None:
            continue
        module = str((root / item.source).resolve())
        built = item.built
        lines = map_lines(text, load_yaml(text), built.tree, built.sites.within(module))
        Path(f"{target}.map.json").write_bytes(map_json(item.source, lines).encode())
        written.append(f"{path}.map.json")
    return tuple(written)


def _export(p: Project) -> ExportResult:
    try:
        return p.export()
    except CompileError as error:
        return ExportResult({}, error.diagnostics, ())


def _report(root: Path, say: Print, result: BuildResult) -> None:
    for value in result.frozen:
        say(
            f"warning: {format_site(value.site, str(root))} calls {value.call} while the tests "
            "load, so the build freezes its value; use fake.* for a value per run, or ${now} "
            "for the time"
        )
    for entry in result.runner_only:
        what = entry.test or f"{entry.path} (the whole file)"
        where = ", ".join(format_site(cb.site, str(root)) for cb in entry.callbacks)
        say(f"skipped {what}: it runs only in the test runner (inline function at {where})")
    files = len([path for path in result.written if not path.endswith(".map.json")])
    say(f"built {files} file{'' if files == 1 else 's'} into {BUILD_ROOT}")


def _clear(root: Path) -> None:
    """Removes the Python build folder, and nothing outside the project."""
    folder = root / BUILD_ROOT
    if not folder.exists() and not folder.is_symlink():
        return
    if folder.is_symlink() or not str(folder.resolve()).startswith(os.path.join(str(root), "")):
        raise ValueError(f"{BUILD_ROOT} leads outside the project; remove it by hand")
    shutil.rmtree(folder)


def _finish(root: Path, say: Print, options: BuildOptions, loaded: _Loaded) -> BuildResult:
    frozen = tuple(loaded.frozen)
    env = options.get("env")
    with Project(root, env=env) if env is not None else Project(root) as p:
        for source, builder in loaded.builders:
            p.add(builder, source)
        exported = _export(p)
        problems = _in_code(exported.diagnostics)
        for item in problems:
            say(format_diagnostic(item, str(root)))
        if any(item.severity == "error" for item in problems):
            say("error: the code tests do not compile")
            return BuildResult(FAILED, frozen=frozen)
        written = _write(root, p, exported.files)
    cut = exported.runner_only
    exit_code = RUNNER_ONLY if options.get("portable") and cut else BUILT
    result = BuildResult(exit_code, written, cut, frozen)
    _report(root, say, result)
    if exit_code == RUNNER_ONLY:
        say(f"error: --portable: {len(cut)} left out, as only the test runner runs them")
    return result


def build(**options: Unpack[BuildOptions]) -> BuildResult:
    """`vc build` for Python (D335, D1080).

    Loads every `test_*.py`, `*_test.py` and `*.vc.py` module under the root, exports the files
    they build through `vc sdk serve`, and writes them with their line maps (D1081) to
    `.vibranium/build/py/`, which it clears first. Values computed while loading are frozen
    (D341); tests with an inline function are left out and listed (D1075).
    """
    say = options.get("print", _stderr)
    root = Path(options.get("root", ".")).resolve()
    try:
        _clear(root)
    except (OSError, ValueError) as error:
        say(f"error: could not clear {BUILD_ROOT}: {error}")
        return BuildResult(FAILED)
    try:
        loaded = _load(root)
    except Exception:
        say(f"error: could not load the code tests: {traceback.format_exc().rstrip()}")
        return BuildResult(FAILED)
    if not loaded.builders:
        say(f"no code tests: no module under {root} matching test_*.py builds a file")
        return BuildResult(BUILT, frozen=tuple(loaded.frozen))
    try:
        return _finish(root, say, options, loaded)
    except Exception as error:
        say(f"error: {error}")
        return BuildResult(FAILED, frozen=tuple(loaded.frozen))
