"""Projects for pytester runs, served by the fake `vc sdk serve` in its runner mode."""

from __future__ import annotations

import json
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
import pytest_vibranium.plugin  # noqa: F401 - loaded once, so in-process runs reuse its protos

import vibranium  # noqa: F401

FAKE_SCRIPT = Path(__file__).parents[2] / "tests" / "fixtures" / "fake_vc.py"

CONFIG = "syntaxVersion: 2\nprofiles:\n  - id: dev\n    default: true\n"


@pytest.fixture(scope="session")
def fake_bin(tmp_path_factory: pytest.TempPathFactory) -> str:
    script = tmp_path_factory.mktemp("bin") / "vc"
    script.write_text(f'#!/bin/sh\nexec "{sys.executable}" "{FAKE_SCRIPT}" "$@"\n')
    script.chmod(0o755)
    return str(script)


Write = Callable[[dict[str, str]], Path]


@pytest.fixture
def project(pytester: pytest.Pytester, fake_bin: str, monkeypatch: pytest.MonkeyPatch) -> Write:
    """Writes files into a vc project at the pytester root that the fake serves."""
    monkeypatch.setenv("VIBRANIUM_BIN", fake_bin)
    monkeypatch.setenv("FAKE_VC_MODE", "runner")
    monkeypatch.setenv("FAKE_VC_LOG_FILE", str(pytester.path / "fake.log"))
    monkeypatch.delenv("PYTEST_ADDOPTS", raising=False)

    def write(files: dict[str, str]) -> Path:
        for path, text in {"vibranium.config.yaml": CONFIG, **files}.items():
            target = pytester.path / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(text.encode())
        return pytester.path

    return write


def logged(root: Path, key: str) -> list[Any]:
    """The fake's log entries that hold `key`, each as that key's value."""
    path = root / "fake.log"
    if not path.exists():
        return []
    entries = [json.loads(line) for line in path.read_text().splitlines() if line]
    return [entry[key] for entry in entries if key in entry]


def line_in(text: str, marker: str) -> int:
    """The 1-based line of the one line of `text` holding `marker`."""
    found = [n for n, line in enumerate(text.split("\n"), 1) if marker in line]
    assert len(found) == 1, f"{marker} is on {len(found)} lines"
    return found[0]
