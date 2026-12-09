"""Regenerate tests/fixtures/emit_corpus.json: trees, and the YAML the TypeScript emitter writes for them.

Run from sdks/python: `uv run python scripts/emit_corpus.py`. It needs node through mise. The
test `test_emit_corpus.py` checks that the Python emitter writes the same bytes (D1113).
"""

from __future__ import annotations

import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "tests" / "fixtures" / "emit_corpus.json"
SEED = 1113
CASES = 700

PIECES = [
    "a",
    "Ada",
    "x1",
    " ",
    "  ",
    "\n",
    "\n\n",
    "\t",
    ":",
    ": ",
    "#",
    " #",
    "-",
    "- ",
    "?",
    "? ",
    '"',
    "'",
    "[",
    "]",
    "{",
    "}",
    ",",
    "%",
    "@",
    "`",
    "|",
    ">",
    "!",
    "&",
    "*",
    ".",
    "\\",
    "\x07",
    "\x00",
    "\x1b",
    "\x85",
    "\xa0",
    " ",
    "é",
    "😀",
    "---",
    "...",
    "true",
    "False",
    "null",
    "~",
    "0x1F",
    "0o17",
    "1e5",
    ".5",
    "-3",
    "+4.",
    ".inf",
    ".NaN",
    "${var.userId}",
    "/users/",
]
FIXED = [
    "",
    " ",
    "\n",
    "a\n",
    "a\n\n",
    "a\n\n\n",
    "\na",
    "\n\na",
    " a",
    "a ",
    "a\n ",
    "a \nb",
    "a\n b",
    "a\nb",
    "a\nb\n",
    "line one\nline two\n",
    "  lead\nx",
    "---",
    "--- x",
    "...",
    "%x",
    "a\n---\nb",
    "a\n...\nb",
    "x: y",
    "x #y",
    "-",
    "- a",
    "?",
    "? a",
    "true",
    "TRUE",
    "True",
    "yes",
    "no",
    "on",
    "null",
    "Null",
    "~",
    "12",
    "-12",
    "+12",
    "012",
    "0o12",
    "0x1f",
    "1.5",
    "1.",
    ".5",
    "1e3",
    "1.5E-3",
    ".inf",
    "-.Inf",
    ".nan",
    "1_000",
    "a, b",
    "[a]",
    "{a}",
    'say "hi"',
    "it's",
    'it\'s "both"',
    "tab\there",
    "bell\x07",
    "nul\x00",
    "\x7f",
    "nel\x85",
    "\ud800",
    "a long line that is longer than forty characters\nand then a second one",
    "short\nlines",
    "trailing space \nnext",
    "a" * 120,
    "😀 emoji",
    "${var.x} | upper",
]
KEYS = [
    "id",
    "name",
    "a",
    "b",
    "tests",
    "apis",
    "beforeAll",
    "afterAll",
    "beforeEach",
    "afterEach",
    "beforeRun",
    "afterRun",
    "tags",
    "key: x",
    "1",
    "true",
    "a b",
    "-x",
    "#",
    "",
    "x\ny",
]


def _text(rng: random.Random) -> str:
    if rng.random() < 0.4:
        return rng.choice(FIXED)
    return "".join(rng.choice(PIECES) for _ in range(rng.randint(1, 6)))


def _scalar(rng: random.Random) -> object:
    kind = rng.random()
    if kind < 0.6:
        return _text(rng)
    if kind < 0.7:
        return rng.choice([0, 1, -1, 42, 10**15, 2**53])
    if kind < 0.8:
        return rng.choice([0.5, -2.25, 1e21, 1e-7, 123456.789, 1.0, 3e-6, 1.5e300, -1e-9])
    if kind < 0.9:
        return rng.choice([True, False])
    return None


def _value(rng: random.Random, depth: int) -> object:
    roll = rng.random()
    if depth > 3 or roll < 0.45:
        return _scalar(rng)
    if roll < 0.6:
        return [_scalar(rng) for _ in range(rng.randint(0, 4))]
    if roll < 0.8:
        return [_value(rng, depth + 1) for _ in range(rng.randint(0, 3))]
    return _map(rng, depth + 1)


def _map(rng: random.Random, depth: int) -> dict[str, object]:
    out: dict[str, object] = {}
    for _ in range(rng.randint(0, 5)):
        key = rng.choice(KEYS) if rng.random() < 0.7 else _text(rng)
        out[key] = _value(rng, depth)
    return out


def _top(rng: random.Random) -> object:
    tree = _map(rng, 0)
    if rng.random() < 0.5:
        tree["tests"] = [_map(rng, 1) for _ in range(rng.randint(0, 3))]
    if rng.random() < 0.2:
        tree["apis"] = [_map(rng, 1), "x", [1, 2]]
    return tree


def trees() -> list[object]:
    rng = random.Random(SEED)
    fixed: list[object] = [{"v": text} for text in FIXED] + [{text: 1} for text in FIXED if text]
    fixed += [[text] for text in FIXED] + [{"l": [text, "b"]} for text in FIXED]
    fixed += [{"m": {"n": text}} for text in FIXED] + [{"s": [{"t": text}]} for text in FIXED]
    fixed += [text for text in FIXED]
    return fixed + [_top(rng) for _ in range(CASES)]


def main() -> int:
    with tempfile.TemporaryDirectory() as scratch:
        source = Path(scratch) / "trees.json"
        source.write_text(json.dumps(trees()), encoding="utf-8")
        command = [
            "mise",
            "exec",
            "--",
            "node",
            str(HERE / "emit_corpus.mjs"),
            str(source),
            str(OUT),
        ]
        return subprocess.run(command, check=False, cwd=HERE.parent).returncode  # noqa: S603


if __name__ == "__main__":
    sys.exit(main())
