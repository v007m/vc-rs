"""The vc project a pytest session (or xdist worker) runs with: one sidecar, every code test
module's builders added, and one plan of the whole project that collection reads (D338)."""

from __future__ import annotations

import re
import threading
import traceback
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

import vibranium
from pytest_vibranium._failure import VcTestFailedError, failure_text
from vibranium import (
    CallbackEntry,
    CompileError,
    FileBuilder,
    Project,
    SetValue,
    file_id,
    format_diagnostic,
    format_site,
    overlay_path,
)
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb
from vibranium.runner import load_builders

YAML_TEST = ".test.yaml"
CODE_MODULE = ".vc.py"
CONFIG = "vibranium.config.yaml"

Key = tuple[str, int | None, int]
"""A test instance as vc's results name it: the test ID, the example row and the repeat."""


class CollectError(Exception):
    """The project could not be loaded or planned; the message says why, for every vc node."""


@dataclass(frozen=True)
class Instance:
    """One vc test instance, one pytest item."""

    name: str
    """Its label less `<file id>#`: the test name, then its example row and repeat, as vc labels them."""
    test: str
    """The test's full ID."""
    ordinal: int
    """Which instance of its test this is, from 1, as `test:n` selects it (D140)."""
    example_row: int | None
    repeat_index: int

    @property
    def key(self) -> Key:
        return (self.test, self.example_row, self.repeat_index)


def key_of(test: results_pb.Test) -> Key:
    row = test.example_row if test.HasField("example_row") else None
    return (test.id, row, test.repeat_index)


@dataclass(frozen=True)
class Options:
    root: Path
    profile: tuple[str, ...] = ()
    sets: dict[str, SetValue] = field(default_factory=dict)
    timeout: float = 300.0
    """How long one test instance may take, in seconds."""
    batch: bool = True
    """Run each vc file's chosen instances in one run; off in an xdist worker, which cannot tell
    which items it will get, so each item runs alone there."""


def _grouped(planned: tuple[events_pb.PlannedInstance, ...]) -> dict[str, list[Instance]]:
    files: dict[str, list[Instance]] = defaultdict(list)
    seen: dict[str, int] = defaultdict(int)
    for item in planned:
        owner = item.test.partition("#")[0]
        seen[item.test] += 1
        row = item.example_row if item.HasField("example_row") else None
        name = item.label[len(owner) + 1 :] if item.label.startswith(f"{owner}#") else item.label
        files[owner].append(Instance(name, item.test, seen[item.test], row, item.repeat_index))
    return files


def _compile_failure(root: Path, error: CompileError) -> str:
    lines = [format_diagnostic(d, str(root)) for d in error.diagnostics if d.severity == "error"]
    return "\n".join([*lines, "error: the tests do not compile"])


def _id_line(text: str, test: str) -> int | None:
    """The 1-based line of a test's `id:` in a test file's YAML."""
    pattern = re.compile(rf"^\s*(?:-\s+)?id:\s*['\"]?{re.escape(test)}['\"]?\s*$")
    return next((n for n, line in enumerate(text.splitlines(), 1) if pattern.match(line)), None)


_SDK_FOLDER = Path(vibranium.__file__).resolve().parent


def _user_stack(error: BaseException) -> str:
    """The traceback of an inline function's error, less the SDK's frames that called it."""
    found = traceback.TracebackException.from_exception(error)
    frames = [f for f in found.stack if not Path(f.filename).resolve().is_relative_to(_SDK_FOLDER)]
    found.stack = traceback.StackSummary.from_list(frames)
    return "".join(found.format()).rstrip()


class VcSession:
    """Loaded on first use; `close()` ends its sidecar."""

    def __init__(self, options: Options) -> None:
        self.options = options
        self.root = options.root
        self._lock = threading.Lock()
        self._project: Project | None = None
        self._files: dict[str, list[Instance]] | None = None
        self._error: str | None = None
        self._told = False
        self._ids: dict[int, str] = {}
        self._sites: dict[tuple[str, int, int], list[str]] = defaultdict(list)
        self._sources: dict[str, list[str]] = defaultdict(list)
        self._overlays: dict[str, str] = {}
        self._builders: list[FileBuilder] = []
        self.thrown: list[tuple[BaseException, CallbackEntry]] = []

    def owns(self, path: Path) -> bool:
        """Whether `path` is a vc file of this project the plugin collects."""
        if not path.name.endswith((YAML_TEST, CODE_MODULE)) or not (self.root / CONFIG).is_file():
            return False
        try:
            parts = path.resolve().relative_to(self.root).parts
        except ValueError:
            return False
        return not any(part.startswith(".") for part in parts[:-1])

    def owns_module(self, path: Path) -> bool:
        """Whether a module pytest collects lies in this project, whose builders it runs."""
        try:
            path.resolve().relative_to(self.root)
        except ValueError:
            return False
        return (self.root / CONFIG).is_file()

    def project(self) -> Project:
        """The project with every code test module's builders; raises `CollectError`."""
        with self._lock:
            if self._error is None and self._project is None:
                try:
                    self._project = self._open()
                except Exception:
                    self._error = f"could not load the code tests:\n{traceback.format_exc()}"
            if self._error is not None:
                raise self._failed()
            assert self._project is not None
            return self._project

    def _failed(self) -> CollectError:
        """Why the project cannot run: in full the first time, then pointing back to it."""
        if self._told:
            return CollectError("vc cannot run these tests: the first vc collection error says why")
        self._told = True
        return CollectError(self._error)

    def _open(self) -> Project:
        options = self.options
        p = Project(
            options.root,
            profile=list(options.profile),
            sets=options.sets,
            on_callback_error=lambda error, entry: self.thrown.append((error, entry)),
        )
        try:
            for source, builder in load_builders(options.root):
                self._add(p, source, builder)
        except BaseException:
            p.close()
            raise
        return p

    def _add(self, p: Project, source: str, builder: FileBuilder) -> None:
        p.add(builder, source)
        self._builders.append(builder)
        path = overlay_path(source, builder.kind)
        if builder.kind != "test":
            return
        added = file_id(path, "test")
        self._ids[id(builder)] = added
        site = builder.site
        self._sites[(site.file, site.line, site.column)].append(added)
        self._sources[source].append(added)
        self._overlays[added] = path

    def planned(self) -> dict[str, list[Instance]]:
        """Every planned instance of the project, by file ID; raises `CollectError`."""
        p = self.project()
        with self._lock:
            if self._error is None and self._files is None:
                try:
                    self._files = _grouped(p.plan().planned)
                except CompileError as error:
                    self._error = _compile_failure(self.root, error)
                except Exception as error:
                    self._error = f"vc could not plan the tests: {error}"
            if self._error is not None:
                raise self._failed()
            return self._files or {}

    def ids_from(self, path: Path) -> list[str]:
        """The vc test files a collected file holds: a YAML file's own, or a module's builders'."""
        rel = path.resolve().relative_to(self.root).as_posix()
        if rel.endswith(YAML_TEST):
            return [file_id(rel, "test")]
        self.project()
        return list(self._sources.get(rel, []))

    def id_of(self, builder: FileBuilder) -> str | None:
        """The file ID of a test file builder a module holds; pytest may have imported its own
        copy of the module, so a builder made at the same place, and only one, counts too."""
        self.project()
        found = self._ids.get(id(builder))
        if found is not None:
            return found
        site = builder.site
        made_there = self._sites.get((site.file, site.line, site.column), [])
        return made_there[0] if len(made_there) == 1 else None

    def line_of(self, owner: str, test: str, path: Path) -> int | None:
        """The 1-based line in `path` where a test is written, for pytest's report."""
        name = test.partition("#")[2]
        overlay = self._overlays.get(owner)
        if overlay is None:
            try:
                return _id_line(path.read_text(encoding="utf-8"), name)
            except OSError:
                return None
        p = self.project()
        line = _id_line(p.files().get(overlay, ""), name)
        site = p.site_of(overlay, line, 1) if line is not None else None
        return site.line if site is not None and Path(site.file) == path.resolve() else None

    def failure(self, test: results_pb.Test) -> VcTestFailedError:
        """The failure of `test`, with the traceback of each inline function whose error it reports."""
        p = self.project()
        text = failure_text(test, str(self.root), p.site_of)
        for error, entry in list(self.thrown):
            message = str(error)
            if not message or message not in text:
                continue
            stack = _user_stack(error)
            text += f"\n\nthe inline function at {format_site(entry.site, str(self.root))} raised:\n{stack}"
        return VcTestFailedError(test, text)

    def close(self) -> None:
        with self._lock:
            project, self._project = self._project, None
        if project is not None:
            project.close()
