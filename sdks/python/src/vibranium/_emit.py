"""A definition file's YAML text in the house style, byte for byte as the TypeScript SDK writes it.

The rules are those of `emitYaml` in the TypeScript SDK (npm `yaml` 2.9.1 with lineWidth 0,
indentSeq and no flow padding): lists of scalars on one line, blank lines before `tests`,
`apis` and the lifecycle blocks and between their items, no document markers.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field

from vibranium._node import Plain
from vibranium._numbers import js_number
from vibranium._yamlstr import Ctx, Text, text_scalar

STEP = "  "
MAX_KEY = 1024
SECTIONS = frozenset({"tests", "apis"})
LIFECYCLE = frozenset({"beforeAll", "afterAll", "beforeEach", "afterEach", "beforeRun", "afterRun"})


@dataclass(frozen=True)
class _At:
    """Where a value is written: its indent, whether inside a flow list, and which items get a blank line."""

    indent: str
    in_flow: bool = False
    spaced: frozenset[str | int] = field(default_factory=frozenset)


def _is_scalar(value: Plain) -> bool:
    return not isinstance(value, list | dict)


def _is_flow(value: Plain, at: _At) -> bool:
    if at.in_flow or (isinstance(value, list | dict) and not value):
        return True
    return isinstance(value, list) and all(_is_scalar(item) for item in value)


def _scalar(value: Plain, ctx: Ctx) -> Text:
    if value is None:
        return Text("null")
    if isinstance(value, bool):
        return Text("true" if value else "false")
    if isinstance(value, int | float):
        return Text(js_number(value))
    if isinstance(value, str):
        return text_scalar(value, ctx)
    raise TypeError(f"{type(value).__name__} is not a scalar")


def _write(value: Plain, at: _At) -> Text:
    if isinstance(value, dict):
        if not value:
            return Text("{}")
        return _flow(list(value.items()), at) if at.in_flow else _block_map(value, at)
    if isinstance(value, list):
        if _is_flow(value, at):
            return _flow(value, at)
        return _block_seq(value, at)
    return _scalar(value, Ctx(indent=at.indent, in_flow=at.in_flow))


def _flow(items: Sequence[Plain] | Sequence[tuple[str, Plain]], at: _At) -> Text:
    start, end = ("[", "]") if not items or not isinstance(items[0], tuple) else ("{", "}")
    if not items:
        return Text(start + end)
    inner = _At(at.indent + STEP + STEP, in_flow=True)
    lines = []
    for index, item in enumerate(items):
        if isinstance(item, tuple):
            text = _pair(item[0], item[1], inner).text
        else:
            text = _write(item, inner).text
        lines.append(text + ("," if index < len(items) - 1 else ""))
    if any("\n" in line for line in lines):
        body = "".join(f"\n{STEP}{at.indent}{line}" if line else "\n" for line in lines)
        return Text(f"{start}{body}\n{at.indent}{end}")
    return Text(start + " ".join(lines) + end)


def _join(lines: list[str], indent: str) -> str:
    out = lines[0]
    for line in lines[1:]:
        out += f"\n{indent}{line}" if line else "\n"
    return out


def _block_seq(items: list[Plain], at: _At) -> Text:
    item_at = _At(at.indent + STEP)
    lines: list[str] = []
    keep = False
    for index, item in enumerate(items):
        if index in at.spaced and not keep:
            lines.append("")
        text = _write(item, item_at)
        keep = text.chomp_keep
        lines.append("- " + text.text)
    return Text(_join(lines, at.indent), chomp_keep=keep)


def _spacing(value: dict[str, Plain], at: _At) -> tuple[frozenset[str | int], dict[str, _At]]:
    """At the top level: the keys a blank line goes before, and the sections whose items it parts."""
    if at.indent or at.in_flow:
        return frozenset(), {}
    spaced: set[str | int] = set()
    sections: dict[str, _At] = {}
    previous = ""
    for key, item in value.items():
        opens_lifecycle = key in LIFECYCLE and previous not in LIFECYCLE
        if previous and (key in SECTIONS or opens_lifecycle):
            spaced.add(key)
        if key in SECTIONS and isinstance(item, list):
            parted = frozenset(i for i, x in enumerate(item) if i > 0 and isinstance(x, dict))
            sections[key] = _At(STEP, spaced=parted)
        previous = key
    return frozenset(spaced), sections


def _block_map(value: dict[str, Plain], at: _At) -> Text:
    spaced, sections = _spacing(value, at)
    lines: list[str] = []
    keep = False
    for key, item in value.items():
        if key in spaced and not keep:
            lines.append("")
        text = _pair(key, item, at, sections.get(key))
        keep = text.chomp_keep
        lines.append(text.text)
    return Text(_join(lines, at.indent), chomp_keep=keep)


def _pair(key: str, value: Plain, at: _At, value_at: _At | None = None) -> Text:
    if len(key) > MAX_KEY:
        raise ValueError(f"a key longer than {MAX_KEY} characters cannot be written: {key[:40]}…")
    inner = at.indent + STEP
    head = text_scalar(key, Ctx(indent=inner, implicit_key=True, in_flow=at.in_flow)).text + ":"
    written = _write(value, value_at or _At(inner, in_flow=at.in_flow))
    if isinstance(value, list | dict):
        multi = "\n" in written.text or not _is_flow(value, at)
        gap = f"\n{inner}" if multi else " "
    else:
        gap = "" if not written.text or written.text.startswith("\n") else " "
    return Text(head + gap + written.text, chomp_keep=written.chomp_keep)


def emit_yaml(tree: Plain) -> str:
    """A definition file's YAML text in the house style."""
    if isinstance(tree, Mapping) and not isinstance(tree, dict):
        tree = dict(tree)
    return _write(tree, _At("")).text + "\n"
