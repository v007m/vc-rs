"""Shared fixtures: the fake `vc sdk serve` (`fixtures/fake_vc.py`) and projects served by it."""

from __future__ import annotations

import json
import os
import sys
import time
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import pytest

from vibranium import Project, RunEvent, project, status, test, test_file
from vibranium.engine.v1 import events_pb2 as events_pb

FAKE_SCRIPT = Path(__file__).parent / "fixtures" / "fake_vc.py"

Fake = Callable[..., Project]


@pytest.fixture(scope="session")
def fake_bin(tmp_path_factory: pytest.TempPathFactory) -> str:
    """An executable that runs the fake with this interpreter, as VIBRANIUM_BIN points to one."""
    script = tmp_path_factory.mktemp("bin") / "vc"
    script.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{FAKE_SCRIPT}" "$@"\n')
    script.chmod(0o755)
    return str(script)


@pytest.fixture
def fake_env(fake_bin: str) -> Callable[..., dict[str, str]]:
    def make(mode: str = "", **extra: str) -> dict[str, str]:
        return {**os.environ, "VIBRANIUM_BIN": fake_bin, "FAKE_VC_MODE": mode, **extra}

    return make


@pytest.fixture
def fake(
    tmp_path_factory: pytest.TempPathFactory, fake_env: Callable[..., dict[str, str]]
) -> Iterator[Fake]:
    """Projects in fresh roots, each served by the fake in `mode`; all closed after the test."""
    made: list[Project] = []

    def make(mode: str = "", env: dict[str, str] | None = None, **options: Any) -> Project:
        root = tmp_path_factory.mktemp("vc-sdk").resolve()
        made.append(project(root, env=fake_env(mode, **(env or {})), **options))
        return made[-1]

    yield make
    for item in made:
        item.close()


def logged(path: Path) -> list[Any]:
    """The fake's FAKE_VC_LOG_FILE entries."""
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text().splitlines() if line]


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    try:
        done, _ = os.waitpid(pid, os.WNOHANG)
    except ChildProcessError:
        return True
    return done == 0


def wait_for(check: Callable[[], bool], timeout: float = 5.0) -> None:
    deadline = time.monotonic() + timeout
    while not check():
        if time.monotonic() > deadline:
            raise AssertionError("the condition never held")
        time.sleep(0.01)


def echoed(event: RunEvent | None) -> str:
    """What the fake echoes in a warning's message."""
    if event is None or not isinstance(event.data, events_pb.Warned):
        return ""
    return event.data.warning.message


def ok_file() -> Any:
    return test_file("Ok").tests(test("ok").call("users#get"))


def broken() -> Any:
    return test_file("Broken").tests(
        test("callsNothing")
        .call("BROKEN")  # SITE:broken
        .expect(status(200))
    )


def line_of(path: str, marker: str) -> int:
    lines = Path(path).read_text().splitlines()
    return next(n for n, line in enumerate(lines, 1) if marker in line)
