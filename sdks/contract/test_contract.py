"""The cross-language contract suite (D339): each scenario runs as YAML, as Python code tests, as
TypeScript code tests when `VIBRANIUM_NODE` names a node binary, and as Go code tests when
`VIBRANIUM_GO` names a go binary, and their CTRF reports must be equal once what differs from run
to run is dropped (`normalized`).

The YAML is the site's example project (`site/src/examples`), copied for each run; the code legs
run in a copy with no test or load YAML, so only the scenario's files run. Each run gets a fresh
demo server on port 7421, so each run meets the same data, unless the scenario starts its own. It
needs a real vc in `VIBRANIUM_BIN`. Run it from `sdks/python`:

    VIBRANIUM_BIN=$PWD/../../target/debug/vc uv run pytest ../contract/test_contract.py
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any, cast

import pytest

import vibranium

HERE = Path(__file__).resolve().parent
EXAMPLES = HERE.parents[1] / "site" / "src" / "examples"
SCENARIOS = sorted(p.name for p in (HERE / "scenarios").iterdir() if (p / "scenario.py").is_file())
PORT = "7421"
BUILT = re.compile(r"\.vibranium/build/(?:ts|py|go)/")
TIMINGS = ("start", "stop", "duration")
SOURCE = re.compile(r"""^\s*['"](services/[^'"]+)\.vc\.(?:py|ts)['"],?\s*$""", re.MULTILINE)

VC = os.environ.get("VIBRANIUM_BIN", "")
pytestmark = pytest.mark.skipif(not Path(VC).is_file(), reason="VIBRANIUM_BIN names no vc")


def _env() -> dict[str, str]:
    """The environment a run gets: `vc` first on PATH for the scenarios' `command:` actions. Never
    a fixture value or a test argument, so pytest never prints it."""
    return {**os.environ, "PATH": os.pathsep.join([str(Path(VC).parent), os.environ["PATH"]])}


def _scenario_text(scenario: str) -> str:
    return (HERE / "scenarios" / scenario / "scenario.py").read_text(encoding="utf-8")


@contextmanager
def _demo(scenario: str) -> Iterator[None]:
    """A fresh demo server for one run, unless the scenario starts and stops its own."""
    if "vc demo start" in _scenario_text(scenario):
        yield
        return
    subprocess.run(  # noqa: S603
        [VC, "demo", "start", "--port", PORT, "--detach"],
        check=True,
        env=_env(),
        capture_output=True,
    )
    try:
        yield
    finally:
        subprocess.run(  # noqa: S603
            [VC, "demo", "stop", "--port", PORT], check=False, env=_env(), capture_output=True
        )


def _project(into: Path, keep_tests: bool) -> Path:
    shutil.copytree(EXAMPLES, into, ignore=shutil.ignore_patterns(".vibranium"))
    for path in into.rglob("*.yaml"):
        if path.name.endswith(".load.yaml") or (
            not keep_tests and path.name.endswith(".test.yaml")
        ):
            path.unlink()
    return into


def _file_ids(scenario: str) -> list[str]:
    """The scenario's file IDs, from the sources its `scenario.py` names."""
    return [".".join(source.split("/")[1:]) for source in SOURCE.findall(_scenario_text(scenario))]


def _report(out: Path) -> dict[str, Any]:
    found = sorted(out.rglob("ctrf.json"))
    assert len(found) == 1, f"one ctrf.json in {out}, found {found}"
    report: dict[str, Any] = json.loads(found[0].read_text(encoding="utf-8"))
    return report


def run_yaml(scenario: str, tmp: Path) -> dict[str, Any]:
    root = _project(tmp / "yaml", keep_tests=True)
    out = root / "out"
    args = [VC, "run", "--project", str(root), "--report", "ctrf", "--out", str(out)]
    with _demo(scenario):
        done = subprocess.run(  # noqa: S603
            [*args, *_file_ids(scenario)], check=False, env=_env(), capture_output=True, text=True
        )
    assert done.returncode in (0, 1), done.stderr
    return _report(out)


def run_code(lang: str, scenario: str, tmp: Path) -> dict[str, Any]:
    if lang == "py":
        command = [sys.executable, str(HERE / "py" / "run.py")]
    elif lang == "go":
        command = [os.environ.get("VIBRANIUM_GO", ""), "-C", str(HERE), "run", "./go/run"]
    else:
        command = [os.environ.get("VIBRANIUM_NODE", ""), str(HERE / "ts" / "run.mjs")]
    root = _project(tmp / lang, keep_tests=False)
    out = tmp / f"out-{lang}"
    with _demo(scenario):
        done = subprocess.run(  # noqa: S603
            [*command, str(HERE / "scenarios" / scenario), str(root), str(out)],
            check=False,
            env=_env(),
            capture_output=True,
            text=True,
        )
    assert done.returncode == 0, done.stderr
    return _report(out)


def _source_paths(value: object, places: bool) -> object:
    """Build paths read as source paths; without `places`, a place in a test file loses its line
    and column, as a hand-written test file need not be laid out as the builders write it."""
    if isinstance(value, list):
        return [_source_paths(v, places) for v in value]
    if isinstance(value, str):
        return BUILT.sub("", value)
    if not isinstance(value, dict):
        return value
    found = {k: _source_paths(v, places) for k, v in value.items()}
    path = found.get("path", found.get("filePath"))
    if not places and isinstance(path, str) and path.endswith(".test.yaml"):
        found.pop("line", None)
        found.pop("column", None)
    return found


def _settled(check: dict[str, Any]) -> None:
    key = str(check.get("key", ""))
    if key.startswith("timing") or key.endswith(".id"):
        check.pop("actual", None)
    if key.endswith(".id") and not isinstance(check.get("expected"), dict):
        check.pop("expected", None)


def normalized(report: dict[str, Any], places: bool = True) -> dict[str, Any]:
    """A report less what differs from run to run: the summary's and each test's timings, what a
    timing check measured, the ids an `id` check met (the demo hands them out in the order tests
    that run at once reach it), the seed the run picked, and the order tests and cleanups finished
    in (both are sorted). Build paths read as the source paths vc reports for YAML."""
    found = cast("dict[str, Any]", _source_paths(report, places))
    results = found["results"]
    for item in [results["summary"], *results["tests"]]:
        for key in TIMINGS:
            item.pop(key, None)
    for test in results["tests"]:
        extra = test.get("extra") or {}
        for check in extra.get("checks") or []:
            _settled(check)
        for step in extra.get("steps") or []:
            for check in step.get("checks") or []:
                _settled(check)
    extra = results.get("extra") or {}
    extra.pop("seed", None)
    results["tests"].sort(key=lambda t: json.dumps(t, sort_keys=True))
    if isinstance(extra.get("cleanups"), list):
        extra["cleanups"].sort(key=lambda c: json.dumps(c, sort_keys=True))
    return found


def differences(got: object, want: object, at: str = "") -> list[str]:
    """Each place two normalized reports differ, as `path: got != want`."""
    if isinstance(got, dict) and isinstance(want, dict):
        keys = sorted(set(got) | set(want))
        return [d for k in keys for d in differences(got.get(k), want.get(k), f"{at}.{k}")]
    if isinstance(got, list) and isinstance(want, list) and len(got) == len(want):
        pairs = enumerate(zip(got, want, strict=True))
        return [d for i, (g, w) in pairs for d in differences(g, w, f"{at}[{i}]")]
    return [] if got == want else [f"{at}: {got!r} != {want!r}"]


def test_differences_name_each_place() -> None:
    assert differences({"a": [1, {"b": 2}]}, {"a": [1, {"b": 3}], "c": 4}) == [
        ".a[1].b: 2 != 3",
        ".c: None != 4",
    ]


def test_normalized_drops_what_differs_from_run_to_run() -> None:
    built = ".vibranium/build/py/services/b.test.yaml"
    timing = {"key": "timing.total", "actual": 0.2, "location": {"path": built, "line": 9}}
    given = {"key": "body.match.id", "expected": "4", "actual": "4"}
    typed = {"key": "body.match.id", "expected": {"$type": "string"}, "actual": "3"}
    report = {
        "results": {
            "summary": {"tests": 2, "start": 5, "stop": 9},
            "tests": [
                {"name": "b", "duration": 3, "filePath": built, "line": 4},
                {"name": "a", "extra": {"checks": [timing, given, typed]}},
            ],
            "extra": {"seed": 42, "cleanups": [{"n": 2}, {"n": 1}]},
        }
    }
    path = "services/b.test.yaml"
    placed = {"key": "timing.total", "location": {"path": path, "line": 9}}
    ids = [{"key": "body.match.id"}, {"key": "body.match.id", "expected": {"$type": "string"}}]
    assert normalized(report) == {
        "results": {
            "summary": {"tests": 2},
            "tests": [
                {"name": "a", "extra": {"checks": [placed, *ids]}},
                {"name": "b", "filePath": path, "line": 4},
            ],
            "extra": {"cleanups": [{"n": 1}, {"n": 2}]},
        }
    }
    unplaced = normalized(report, places=False)["results"]["tests"]
    assert unplaced[0]["extra"]["checks"][0]["location"] == {"path": path}
    assert unplaced[1] == {"name": "b", "filePath": path}


def test_every_scenario_names_its_files() -> None:
    assert SCENARIOS
    for scenario in SCENARIOS:
        assert _file_ids(scenario), f"{scenario} names no services/… source"


def _node() -> None:
    if not Path(os.environ.get("VIBRANIUM_NODE", "")).is_file():
        pytest.skip("VIBRANIUM_NODE names no node")


@pytest.mark.parametrize("scenario", SCENARIOS)
def test_python_reports_what_yaml_reports(scenario: str, tmp_path: Path) -> None:
    want = normalized(run_yaml(scenario, tmp_path), places=False)
    assert want["results"]["summary"]["tests"] > 0
    got = normalized(run_code("py", scenario, tmp_path), places=False)
    assert differences(got, want) == []


@pytest.mark.parametrize("scenario", SCENARIOS)
def test_typescript_reports_what_yaml_reports(scenario: str, tmp_path: Path) -> None:
    _node()
    want = normalized(run_yaml(scenario, tmp_path), places=False)
    got = normalized(run_code("ts", scenario, tmp_path), places=False)
    assert differences(got, want) == []


@pytest.mark.parametrize("scenario", SCENARIOS)
def test_python_and_typescript_report_the_same_places(scenario: str, tmp_path: Path) -> None:
    _node()
    want = normalized(run_code("ts", scenario, tmp_path))
    assert differences(normalized(run_code("py", scenario, tmp_path)), want) == []


def _go() -> None:
    if not Path(os.environ.get("VIBRANIUM_GO", "")).is_file():
        pytest.skip("VIBRANIUM_GO names no go")


def test_every_scenario_has_a_go_side() -> None:
    main = (HERE / "go" / "run" / "main.go").read_text(encoding="utf-8")
    for scenario in SCENARIOS:
        assert (HERE / "scenarios" / scenario / "scenario.go").is_file(), scenario
        assert f'"{scenario}":' in main, f"go/run/main.go does not import {scenario}"


@pytest.mark.parametrize("scenario", SCENARIOS)
def test_go_reports_what_yaml_reports(scenario: str, tmp_path: Path) -> None:
    _go()
    want = normalized(run_yaml(scenario, tmp_path), places=False)
    got = normalized(run_code("go", scenario, tmp_path), places=False)
    assert differences(got, want) == []


@pytest.mark.parametrize("scenario", SCENARIOS)
def test_go_and_python_report_the_same_places(scenario: str, tmp_path: Path) -> None:
    _go()
    want = normalized(run_code("py", scenario, tmp_path))
    assert differences(normalized(run_code("go", scenario, tmp_path)), want) == []


def test_a_run_with_no_files_added_and_no_tests_on_disk_is_refused(tmp_path: Path) -> None:
    """#166: a code-test run that has nothing to run fails as nothing ran, not as an empty pass."""
    project = _project(tmp_path / "project", keep_tests=False)
    p = vibranium.project(project, env={**_env(), "VIBRANIUM_BIN": VC})
    try:
        with pytest.raises(vibranium.EngineError, match="has no tests"):
            p.run().result(60)
    finally:
        p.close()
