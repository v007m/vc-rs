"""What a project's operations take and give: their options, results, and the requests they send."""

from __future__ import annotations

import json
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Literal, TypeAlias, TypedDict

from vibranium._abort import Abort
from vibranium._callback import CallbackEntry, CallbackErrorListener
from vibranium._diagnostics import Diagnostic
from vibranium._errors import OptionError
from vibranium._files import BuiltFile
from vibranium.engine.v1 import engine_pb2 as pb
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb

SetValue: TypeAlias = str | int | float | bool
RunStatus: TypeAlias = Literal["passed", "failed", "cancelled", "unknown"]


class Overrides(TypedDict, total=False):
    """Profiles and `--set` values over the project's, for one operation."""

    profile: str | Sequence[str]
    sets: Mapping[str, SetValue]


class ProjectOptions(Overrides, total=False):
    env: Mapping[str, str]
    """The sidecar's environment, `VIBRANIUM_BIN` included; the process's when absent."""
    on_callback_error: CallbackErrorListener
    """Told of each inline function that raised, before vc fails its hook."""


class SelectOptions(Overrides, total=False):
    """Which tests, as `vc run` selects them."""

    select: str | Sequence[str]
    tags: Sequence[str]
    paths: Sequence[str]
    grep: str
    include_skipped: bool
    repeat: int


class RunOptions(SelectOptions, total=False):
    seed: int | str
    bail: bool
    concurrency: int
    failed: bool
    no_cache: bool
    record: bool
    strict: bool
    reports: Sequence[str]
    out: str
    abort: Abort
    """Cancels the run when it aborts, as `RunHandle.cancel()` does."""


class CallOptions(Overrides, total=False):
    keep: bool


class RunFilter(TypedDict, total=False):
    limit: int
    kind: str
    profile: str
    branch: str
    schedule: str


@dataclass(frozen=True)
class Totals:
    passed: int = 0
    failed: int = 0
    blocked: int = 0
    flaky: int = 0
    skipped: int = 0
    allowed_failures: int = 0
    summaries_failed: int = 0
    """Summaries whose gates failed; each fails the run (D1319)."""


@dataclass(frozen=True)
class RunResult:
    status: RunStatus
    ok: bool
    totals: Totals
    diagnostics: tuple[Diagnostic, ...]
    """The compile's warnings for the files `add()` added."""
    summaries: tuple[results_pb.Summary, ...] = ()
    """Each summarised test's summary, in the order the run reduced them (D1323)."""
    conversations: tuple[events_pb.Conversed, ...] = ()
    """Each looped call's conversation, in the order their actions ended (D1368): read one with
    `transcript_of`."""


@dataclass(frozen=True)
class RunnerOnly:
    """Work `export()` left out: it calls inline functions only this process holds."""

    path: str
    test: str
    """The test's full ID; empty when the whole file was left out."""
    callbacks: tuple[CallbackEntry, ...]


@dataclass(frozen=True)
class ExportResult:
    files: Mapping[str, str]
    diagnostics: tuple[Diagnostic, ...]
    runner_only: tuple[RunnerOnly, ...]


@dataclass(frozen=True)
class Plan:
    """The test instances a run would run, in order, as `vc plan` gives them."""

    line: str
    tree: str
    instances: int
    notices: tuple[str, ...]
    planned: tuple[events_pb.PlannedInstance, ...]
    diagnostics: tuple[Diagnostic, ...]


@dataclass(frozen=True)
class SavedValue:
    name: str
    source: str
    """Where it came from, as written: `${response.body.id}`."""
    value: str


@dataclass(frozen=True)
class CallResult:
    exit: int
    ok: bool
    text: str
    status: int | None
    body: object
    saved: tuple[SavedValue, ...]
    notices: tuple[str, ...]
    checks: tuple[results_pb.Check, ...]
    exchange: results_pb.Exchange | None


@dataclass(frozen=True)
class AddedFile:
    source: str
    """The module it came from, relative to the project root."""
    id: str
    text: str
    built: BuiltFile


_STATUS: dict[int, RunStatus] = {
    results_pb.RUN_STATUS_PASSED: "passed",
    results_pb.RUN_STATUS_FAILED: "failed",
    results_pb.RUN_STATUS_CANCELLED: "cancelled",
}


def as_list(value: str | Sequence[str] | None) -> list[str]:
    if value is None:
        return []
    return [value] if isinstance(value, str) else list(value)


def _set_text(value: SetValue) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    return str(value)


def set_list(values: Mapping[str, SetValue] | None) -> list[str]:
    """`key=value` pairs, as `--set` takes them; booleans as `true` and `false`."""
    return [f"{key}={_set_text(value)}" for key, value in (values or {}).items()]


def overrides(options: Overrides) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    if "profile" in options:
        out["profiles"] = as_list(options["profile"])
    if "sets" in options:
        out["sets"] = set_list(options["sets"])
    return out


def selection(options: SelectOptions) -> dict[str, Any]:
    chosen: dict[str, Any] = {
        "ids": as_list(options.get("select")),
        "tags": list(options.get("tags", ())),
        "paths": list(options.get("paths", ())),
        "includeSkipped": options.get("include_skipped", False),
    }
    if "grep" in options:
        chosen["grep"] = options["grep"]
    return chosen


def plan_request(options: SelectOptions, program: str) -> dict[str, Any]:
    request: dict[str, Any] = {"selection": selection(options), **overrides(options)}
    if "repeat" in options:
        request["repeat"] = options["repeat"]
    if program:
        request["program"] = program
    return request


_OPTIONAL = (("concurrency", "concurrency"), ("record", "record"), ("out", "out"))


def run_request(options: RunOptions, program: str, handle: str) -> dict[str, Any]:
    """The `engine/run` request, as `RunRequest` JSON: the seed as text, since it is a uint64."""
    request = plan_request(options, program)
    request["handle"] = handle
    if "seed" in options:
        request["seed"] = str(options["seed"])
    request["bail"] = options.get("bail", False)
    request["failed"] = options.get("failed", False)
    request["noCache"] = options.get("no_cache", False)
    request["strict"] = options.get("strict", False)
    request["reports"] = list(options.get("reports", ()))
    for key, field in _OPTIONAL:
        if key in options:
            request[field] = options[key]  # type: ignore[literal-required]
    return request


def run_result(
    finished: events_pb.RunFinished | None,
    diagnostics: tuple[Diagnostic, ...],
    summaries: tuple[results_pb.Summary, ...] = (),
    conversations: tuple[events_pb.Conversed, ...] = (),
) -> RunResult:
    status = _STATUS.get(finished.status, "unknown") if finished is not None else "unknown"
    counts = finished.totals if finished is not None else results_pb.Totals()
    totals = Totals(
        counts.passed,
        counts.failed,
        counts.blocked,
        counts.flaky,
        counts.skipped,
        counts.allowed_failures,
        counts.summaries_failed,
    )
    return RunResult(status, status == "passed", totals, diagnostics, summaries, conversations)


def failed_with_files() -> OptionError:
    return OptionError(
        "failed",
        "it reruns the tests that failed in the last run of the files on disk, which the builders' "
        "files may not match, so it cannot be used once add() has added files: rerun failures with "
        "`select` (their test IDs), or from a project with no code files",
    )


def _response_parts(text: str) -> tuple[int | None, object]:
    """The status and JSON body of `responseJson`, the response as `{status, headers, body, timing}`."""
    try:
        response = json.loads(text) if text else None
    except ValueError:
        return None, None
    if not isinstance(response, dict):
        return None, None
    status = response.get("status")
    known = status if isinstance(status, int) and not isinstance(status, bool) else None
    return known, response.get("body")


def call_result(response: pb.CallResponse) -> CallResult:
    status, body = _response_parts(response.response_json)
    saved = tuple(SavedValue(s.name, getattr(s, "from"), s.value) for s in response.saved)
    exchange = response.exchange if response.HasField("exchange") else None
    return CallResult(
        exit=response.exit,
        ok=response.exit == 0,
        text=response.text,
        status=status,
        body=body,
        saved=saved,
        notices=tuple(response.notices),
        checks=tuple(response.checks),
        exchange=exchange,
    )
