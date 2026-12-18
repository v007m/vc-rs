"""A test's `summary` (D1300 to D1313, D1329): typed keys for the builder, and readers of the
`Summary` a run's `summaryFinished` event carries (D1323).

The keys are written as YAML writes them (`passRate`, `firstTokenP95`)."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Literal, TypeAlias, TypedDict

from vibranium._events import RunEvent
from vibranium._matchers import Matcher
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb

Gate: TypeAlias = Matcher | Mapping[str, float | str]
"""An ordering matcher, `is_.gte("90%")` for a share, a number or a duration otherwise (D1301)."""

Scalar: TypeAlias = str | int | float | bool
"""A literal scalar: a matrix value, a cell's value, a group."""


class Distribution(TypedDict, total=False):
    """Each category's share; with a `reference` summing to 1, `distance` gates the total variation."""

    reference: Mapping[str, float]
    distance: Gate


class OverallEntry(TypedDict, total=False):
    """`overall`: each instance's weighted mean of the entries (D1311)."""

    mean: Gate
    passRate: Gate
    ci: Literal[80, 90, 95, 99]
    diff: Gate
    excluded: Gate


class SummaryEntry(TypedDict, total=False):
    """One `summary.scores` entry: every key measures, and a gate on it also judges."""

    mean: Gate
    passRate: Gate
    ci: Literal[80, 90, 95, 99]
    diff: Gate
    excluded: Gate
    k: int
    passAny: int | Gate
    passAll: int | Gate
    groupBy: str
    """An example column whose values make the groups, or `tag:<ns>` for each row's tags in a namespace."""
    groupBaseline: Scalar
    gap: Gate
    worstGroup: Gate
    """The lowest group mean; needs `groupBy`."""
    entropy: Gate
    distribution: Distribution
    labels: str
    tpr: Gate
    tnr: Gate
    kappa: Gate


class CellBaseline(TypedDict):
    """A cell of the test's matrix: the named vars replaced, the rest from the cell compared."""

    cell: Mapping[str, Scalar]


class TestBaseline(TypedDict):
    """Another test over the same rows, by its ID."""

    test: str


Baseline: TypeAlias = CellBaseline | TestBaseline
"""What `diff` compares with (D1310): `{"cell": {"model": "o3"}}` or `{"test": "a.b#c"}`."""


class Summary(TypedDict, total=False):
    """A test's `summary`: entries by `expect.scores` label, `overall`, the settings and the metrics."""

    scores: Mapping[str, SummaryEntry]
    overall: OverallEntry
    cluster: str
    baseline: Baseline
    cost: Gate
    p50: Gate
    p90: Gate
    p95: Gate
    p99: Gate
    max: Gate
    firstTokenP50: Gate
    firstTokenP95: Gate
    firstTokenP99: Gate
    perTokenP95: Gate


def summary_of(event: RunEvent) -> results_pb.Summary | None:
    """The summary a `summaryFinished` event carries; `None` for any other event."""
    if isinstance(event.data, events_pb.SummaryFinished):
        return event.data.summary
    return None


def _cell(summary: results_pb.Summary, cell: str) -> results_pb.CellSummary | None:
    return next((found for found in summary.cells if found.label == cell), None)


def summary_stat(
    summary: results_pb.Summary, label: str, reducer: str, cell: str = ""
) -> results_pb.Stat | None:
    """The statistic `reducer` (`passRate`, `passAll`, `diff`) of the score `label` (or
    `overall`) in the cell labelled `cell` (`model=o3`; empty without a matrix)."""
    found = _cell(summary, cell)
    entry = next((one for one in found.entries if one.label == label), None) if found else None
    return next((one for one in entry.stats if one.reducer == reducer), None) if entry else None


def summary_gate(
    summary: results_pb.Summary, target: str, cell: str = ""
) -> results_pb.SummaryGate | None:
    """The gate on `target` (`scores.grounded.passRate`, `overall.mean`, `p95`) in `cell`."""
    found = _cell(summary, cell)
    return next((gate for gate in found.gates if gate.target == target), None) if found else None
