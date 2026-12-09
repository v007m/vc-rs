"""The pytest entry point (D338): each vc test instance in a `test_*.py` builder, a `*.vc.py`
module or a `*.test.yaml` file is one pytest item, so `-k`, `--lf`, reruns, xdist and IDEs work."""

from __future__ import annotations

from collections.abc import Callable, Iterator
from pathlib import Path

import pytest
from _pytest._code.code import TerminalRepr, TracebackStyle

from pytest_vibranium._failure import VcTestFailedError
from pytest_vibranium._runs import FileRun
from pytest_vibranium._session import CollectError, Instance, Options, VcSession
from vibranium import CallResult, Project, SetValue, TestFileBuilder
from vibranium.results.v1 import results_pb2 as results_pb

_SESSION = pytest.StashKey[VcSession]()
_SEEN = pytest.StashKey[set[str]]()
_PASSED = {
    results_pb.TEST_STATUS_PASSED,
    results_pb.TEST_STATUS_FLAKY,
    results_pb.TEST_STATUS_ALLOWED_FAILURE,
}


class VcRunError(Exception):
    """vc could not give an instance's result: the run ended early, or the sidecar failed."""


def pytest_addoption(parser: pytest.Parser) -> None:
    group = parser.getgroup("vibranium", "Vibranium tests")
    group.addoption("--vc-root", help="the vc project root (default: the pytest rootdir)")
    group.addoption(
        "--vc-profile", action="append", default=[], help="a vc profile, as `vc run -p`"
    )
    group.addoption(
        "--vc-set", action="append", default=[], metavar="NAME=VALUE", help="as `vc run --set`"
    )
    parser.addini("vibranium_root", "the vc project root, relative to the rootdir")
    parser.addini("vibranium_profile", "vc profiles for every run", type="args", default=[])
    parser.addini("vibranium_timeout", "seconds one vc test instance may take", default="300")


def _sets(given: list[str]) -> dict[str, SetValue]:
    sets: dict[str, SetValue] = {}
    for item in given:
        name, eq, value = item.partition("=")
        if not eq or not name:
            raise pytest.UsageError(f"--vc-set {item}: give it as NAME=VALUE")
        sets[name] = value
    return sets


def _options(config: pytest.Config) -> Options:
    given = config.getoption("vc_root") or config.getini("vibranium_root") or "."
    root = (config.rootpath / str(given)).resolve()
    profile = [*config.getini("vibranium_profile"), *config.getoption("vc_profile")]
    try:
        timeout = float(config.getini("vibranium_timeout"))
    except ValueError:
        raise pytest.UsageError("vibranium_timeout: give it in seconds") from None
    batch = not hasattr(config, "workerinput")
    return Options(root, tuple(profile), _sets(config.getoption("vc_set")), timeout, batch)


def pytest_configure(config: pytest.Config) -> None:
    config.stash[_SESSION] = VcSession(_options(config))


def pytest_unconfigure(config: pytest.Config) -> None:
    session = config.stash.get(_SESSION, None)
    if session is not None:
        session.close()


def vc_session(config: pytest.Config) -> VcSession:
    return config.stash[_SESSION]


class VcItem(pytest.Item):
    """One vc test instance."""

    def __init__(self, *, instance: Instance, **kwargs: object) -> None:
        super().__init__(**kwargs)  # type: ignore[arg-type]
        self.instance = instance

    @property
    def file(self) -> VcTestFile:
        parent = self.parent
        assert isinstance(parent, VcTestFile)
        return parent

    def runtest(self) -> None:
        session = vc_session(self.config)
        if session.options.batch:
            self.file.start(self.session.items)
        outcome = self.file.run.settle(self.instance)
        if isinstance(outcome, str):
            raise VcRunError(outcome)
        if outcome.status in _PASSED:
            return
        if outcome.status == results_pb.TEST_STATUS_SKIPPED:
            reason = outcome.reason or outcome.skip_reason or "skipped"
            # pytest's own skip marks report the item's place, not this line, the same way.
            raise pytest.skip.Exception(reason, _use_item_location=True)
        raise session.failure(outcome)

    def repr_failure(
        self,
        excinfo: pytest.ExceptionInfo[BaseException],
        style: TracebackStyle | None = None,
    ) -> str | TerminalRepr:
        if isinstance(excinfo.value, VcTestFailedError | VcRunError):
            return str(excinfo.value)
        return super().repr_failure(excinfo, style)

    def reportinfo(self) -> tuple[Path, int | None, str]:
        line = vc_session(self.config).line_of(self.file.owner, self.instance.test, self.path)
        return (
            self.path,
            None if line is None else line - 1,
            f"{self.file.owner}#{self.instance.name}",
        )


class VcTestFile(pytest.Collector):
    """One vc test file; its items are its planned instances."""

    def __init__(self, *, owner: str, **kwargs: object) -> None:
        super().__init__(**kwargs)  # type: ignore[arg-type]
        self.owner = owner
        self.run = FileRun(vc_session(self.config), owner, [])

    def collect(self) -> list[pytest.Item | pytest.Collector]:
        session = vc_session(self.config)
        instances = session.planned().get(self.owner, [])
        self.run = FileRun(session, self.owner, instances)
        return [VcItem.from_parent(self, name=item.name, instance=item) for item in instances]

    def start(self, items: list[pytest.Item]) -> None:
        """Starts one run of this file's instances that pytest will run."""
        chosen = [
            item.instance for item in items if isinstance(item, VcItem) and item.parent is self
        ]
        self.run.start(chosen)

    def repr_failure(  # type: ignore[override]  # as pytest's own Collector
        self, excinfo: pytest.ExceptionInfo[BaseException]
    ) -> str | TerminalRepr:
        if isinstance(excinfo.value, CollectError):
            return str(excinfo.value)
        return super().repr_failure(excinfo)


class VcSourceFile(pytest.File):
    """A `*.test.yaml` file or a `*.vc.py` module."""

    def collect(self) -> Iterator[pytest.Item | pytest.Collector]:
        for owner in vc_session(self.config).ids_from(self.path):
            yield VcTestFile.from_parent(self, name=owner, owner=owner)

    def repr_failure(  # type: ignore[override]  # as pytest's own Collector
        self, excinfo: pytest.ExceptionInfo[BaseException]
    ) -> str | TerminalRepr:
        if isinstance(excinfo.value, CollectError):
            return str(excinfo.value)
        return super().repr_failure(excinfo)


def pytest_collect_file(file_path: Path, parent: pytest.Collector) -> pytest.Collector | None:
    if vc_session(parent.config).owns(file_path):
        return VcSourceFile.from_parent(parent, path=file_path)
    return None


@pytest.hookimpl(tryfirst=True)
def pytest_pycollect_makeitem(
    collector: pytest.Module | pytest.Class, name: str, obj: object
) -> pytest.Collector | list[pytest.Collector] | None:
    """A test file builder a `test_*.py` module made is collected there as its vc test file; a
    module that imports it from another collects nothing for it."""
    if not isinstance(obj, TestFileBuilder) or not isinstance(collector, pytest.Module):
        return None
    session = vc_session(collector.config)
    try:
        if not session.owns_module(collector.path):
            return None
        owner = session.id_of(obj)
    except CollectError:
        return VcBrokenFile.from_parent(collector, name=name)
    if owner is None or owner not in session.ids_from(collector.path):
        return None
    seen = collector.stash.setdefault(_SEEN, set())
    if owner in seen:
        return []
    seen.add(owner)
    return VcTestFile.from_parent(collector, name=owner, owner=owner)


class VcBrokenFile(pytest.Collector):
    """A builder of a project that could not be loaded or planned: its collection fails with why."""

    def collect(self) -> list[pytest.Item | pytest.Collector]:
        vc_session(self.config).project()
        return []

    def repr_failure(  # type: ignore[override]  # as pytest's own Collector
        self, excinfo: pytest.ExceptionInfo[BaseException]
    ) -> str | TerminalRepr:
        if isinstance(excinfo.value, CollectError):
            return str(excinfo.value)
        return super().repr_failure(excinfo)


@pytest.fixture(scope="session")
def vc_project(request: pytest.FixtureRequest) -> Project:
    """The session's vc project (one sidecar per xdist worker), with every code test module's builders."""
    return vc_session(request.config).project()


@pytest.fixture(scope="session")
def vc(vc_project: Project) -> Callable[..., CallResult]:
    """Sends one api as `vc call` does: `vc("users#get", {"userId": 1})`."""
    return vc_project.call
