"""A looped call's `tools` entries (D1357), typed for the builder, and readers of the
conversations a run's `conversed` events carry (D1368).

An entry is one of `tool_result(value)`, `tool_results(*values)`, `tool_call(api, …)` or
`tool_error(text)`; text, a list or `file(…)` is shorthand for `tool_result(…)`."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from typing import NotRequired, TypeAlias, TypedDict

from vibranium._events import RunEvent
from vibranium._node import UNSET, Unset, Valueish
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb


class ToolResult(TypedDict):
    """The same result on every call: a value, a template over `tool` or `file(…)`."""

    result: Valueish


class ToolResults(TypedDict):
    """One result per call, in order; the last repeats."""

    results: Sequence[Valueish]


class ToolCall(TypedDict):
    """A project api run with `tool` bound; `result` renders over its response."""

    call: str
    vars: NotRequired[Mapping[str, Valueish]]
    result: NotRequired[Valueish]


class ToolError(TypedDict):
    """The model gets an error result with this text."""

    error: str


ToolEntry: TypeAlias = "ToolResult | ToolResults | ToolCall | ToolError | Valueish"
"""How vc answers one tool the model calls."""


def tool_result(value: Valueish) -> ToolResult:
    """`{result: value}`: `tool_result({"orderId": tool("args.orderId"), "status": "shipped"})`."""
    return {"result": value}


def tool_results(*values: Valueish) -> ToolResults:
    """`{results: [...]}`: the first call gets the first value, and the last one repeats."""
    if not values:
        raise TypeError("tool_results() needs at least one result")
    return {"results": list(values)}


def tool_call(
    api: str, vars: Mapping[str, Valueish] | None = None, result: Valueish | Unset = UNSET
) -> ToolCall:
    """`{call: api, vars, result}`: `tool_call("orders#cancel", {"orderId": tool("args.orderId")})`.
    The api's change or delete is sent only where the profile's `agents.call` allows it (D1375)."""
    entry: ToolCall = {"call": api}
    if vars is not None:
        entry["vars"] = vars
    if not isinstance(result, Unset):
        entry["result"] = result
    return entry


def tool_error(text: str) -> ToolError:
    """`{error: text}`: the model is told the tool failed."""
    return {"error": text}


def conversed_of(event: RunEvent) -> events_pb.Conversed | None:
    """The conversation a `conversed` event carries; `None` for any other event."""
    if isinstance(event.data, events_pb.Conversed):
        return event.data
    return None


def transcript_of(
    conversations: Sequence[events_pb.Conversed], action: str, owner: str | None = None
) -> results_pb.Transcript | None:
    """The transcript of the last conversation of the action labelled `action` (`chat`,
    `call support#agent`), in the test instance labelled `owner` when given; a retried call gives
    its last attempt's. Its texts are there only under `history.bodies: all` (D1382)."""
    found = [
        talk
        for talk in conversations
        if talk.action.label == action and (owner is None or talk.owner.label == owner)
    ]
    return found[-1].transcript if found else None


def tool_names(transcript: results_pb.Transcript) -> list[str]:
    """The tools a conversation called, by name, in the order it called them."""
    return [tool.name for turn in transcript.turns for tool in turn.tools]
