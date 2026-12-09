"""From a position in a written YAML file back to the Python call that wrote it (D1061, D1081)."""

from __future__ import annotations

import bisect
import json
from collections.abc import Iterator

from yaml.nodes import MappingNode, Node, ScalarNode, SequenceNode

from vibranium._node import NodePath, Plain, SiteMap
from vibranium._site import CallSite
from vibranium._yamlload import compose_yaml

MAX_MAP_BYTES = 1 << 20


def _key_text(node: Node) -> str | None:
    return str(node.value) if isinstance(node, ScalarNode) else None


def _path_at(node: Node | None, offset: int, path: NodePath) -> NodePath:
    if isinstance(node, MappingNode):
        for key_node, value_node in node.value:
            key = _key_text(key_node)
            if key is None:
                continue
            end = (value_node or key_node).end_mark.index
            if key_node.start_mark.index <= offset <= end:
                return _path_at(value_node, offset, (*path, key))
    if isinstance(node, SequenceNode):
        for index, item in enumerate(node.value):
            if item.start_mark.index <= offset <= item.end_mark.index:
                return _path_at(item, offset, (*path, index))
    return path


def _line_starts(text: str) -> list[int]:
    starts = [0]
    starts.extend(i + 1 for i, ch in enumerate(text) if ch == "\n")
    return starts


class SourceMap:
    """Maps a line and column of a written file to the call site of the node there."""

    def __init__(self, text: str, sites: SiteMap) -> None:
        self._text = text
        self._sites = sites
        self._root: Node | None = None
        self._starts: list[int] | None = None

    def path_at(self, line: int, column: int) -> NodePath:
        if self._starts is None:
            self._starts = _line_starts(self._text)
            self._root = compose_yaml(self._text)
        at = max(0, min(line - 1, len(self._starts) - 1))
        start = self._starts[at]
        end = self._starts[at + 1] - 1 if at + 1 < len(self._starts) else len(self._text)
        return _path_at(self._root, min(start + max(column - 1, 0), end), ())

    def site_at(self, line: int, column: int) -> CallSite | None:
        return self._sites.nearest(self.path_at(line, column))


def _walk(node: Node | None, path: NodePath) -> Iterator[tuple[Node, NodePath]]:
    if node is None:
        return
    yield node, path
    if isinstance(node, MappingNode):
        for key_node, value_node in node.value:
            key = _key_text(key_node)
            if key is not None:
                yield key_node, (*path, key)
                yield from _walk(value_node, (*path, key))
    elif isinstance(node, SequenceNode):
        for index, item in enumerate(node.value):
            yield from _walk(item, (*path, index))


def _item_id(item: Plain) -> object:
    return item.get("id") if isinstance(item, dict) else None


def _align(path: NodePath, exported: Plain, built: Plain) -> NodePath | None:
    """The built tree's path of an exported node: maps by key, list items by `id` where they have one."""
    out: list[str | int] = []
    for segment in path:
        if isinstance(segment, int):
            if not isinstance(exported, list) or not isinstance(built, list):
                return None
            want = _item_id(exported[segment])
            index = segment
            if want is not None:
                index = next((i for i, x in enumerate(built) if _item_id(x) == want), -1)
            if not 0 <= index < len(built):
                return None
            exported, built = exported[segment], built[index]
            out.append(index)
        else:
            if (
                not isinstance(exported, dict)
                or not isinstance(built, dict)
                or segment not in built
            ):
                return None
            exported, built = exported[segment], built[segment]
            out.append(segment)
    return tuple(out)


def map_lines(text: str, exported: Plain, built: Plain, sites: SiteMap) -> list[list[int]]:
    """The `.map.json` lines of an exported file: `[yamlLine, sourceLine, sourceColumn]`, 1-based, sorted."""
    lines: dict[int, CallSite] = {}
    for node, path in _walk(compose_yaml(text), ()):
        line = node.start_mark.line + 1
        aligned = _align(path, exported, built)
        site = sites.nearest(aligned) if aligned is not None else None
        if site is not None and site.line > 0:
            lines[line] = site
    out: list[list[int]] = []
    for line in sorted(lines):
        site = lines[line]
        if not out or out[-1][1:] != [site.line, site.column]:
            out.append([line, site.line, site.column])
    return out


def map_json(source: str, lines: list[list[int]]) -> str:
    """The `.map.json` text; an error past 1 MiB, which the engine would ignore."""
    text = json.dumps({"version": 1, "source": source, "lines": lines}, separators=(",", ":"))
    if len(text.encode()) > MAX_MAP_BYTES:
        raise ValueError(f"the source map of {source} is over 1 MiB")
    return text + "\n"


def line_index(lines: list[list[int]], line: int) -> int:
    """The entry the engine uses for a YAML line: the last one at or before it."""
    return bisect.bisect_right([entry[0] for entry in lines], line) - 1
