"""The Python guide's examples run, as the TypeScript guide's do: each `python` block titled
`….vc.py` is imported as written and must hold one file builder that emits the `yaml` block after
it. Blocks titled `vc_gen/….py` are written beside them for those examples to import, and every
other `python` block must at least compile."""

from __future__ import annotations

import importlib.util
import re
import sys
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

import pytest

from vibranium import FileBuilder, emit_yaml

GUIDE = Path(__file__).resolve().parents[3] / "site/src/content/docs/guides/python-sdk.mdx"
BLOCK = re.compile(r"```(\w+)([^\n]*)\n(.*?)\n```", re.DOTALL)


@dataclass(frozen=True)
class Block:
    lang: str
    title: str
    body: str


def blocks() -> list[Block]:
    text = GUIDE.read_text(encoding="utf-8")
    found = []
    for lang, meta, body in BLOCK.findall(text):
        title = re.search(r'title="([^"]+)"', meta)
        found.append(Block(lang, title.group(1) if title else "", body))
    return found


def examples() -> list[tuple[Block, str]]:
    found = blocks()
    pairs = []
    for index, block in enumerate(found):
        if block.lang != "python" or not block.title.endswith(".vc.py"):
            continue
        after = found[index + 1] if index + 1 < len(found) else None
        assert after is not None, f"{block.title} is the last block"
        assert after.lang == "yaml", f"{block.title} has no yaml after it"
        pairs.append((block, f"{after.body}\n"))
    return pairs


@pytest.fixture(scope="module")
def scratch(tmp_path_factory: pytest.TempPathFactory) -> Iterator[Path]:
    root = tmp_path_factory.mktemp("guide")
    for block in blocks():
        if block.lang == "python" and block.title.startswith("vc_gen/"):
            path = root / block.title
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f"{block.body}\n", encoding="utf-8")
    (root / "vc_gen/__init__.py").touch()
    sys.path.insert(0, str(root))
    try:
        yield root
    finally:
        sys.path.remove(str(root))
        for name in [n for n in sys.modules if n == "vc_gen" or n.startswith("vc_gen.")]:
            del sys.modules[name]


def load(root: Path, block: Block) -> list[FileBuilder]:
    path = root / block.title
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"{block.body}\n", encoding="utf-8")
    spec = importlib.util.spec_from_file_location(f"guide_{path.stem.replace('.', '_')}", path)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return [value for value in vars(module).values() if isinstance(value, FileBuilder)]


def test_the_guide_has_examples() -> None:
    assert len(examples()) >= 4


@pytest.mark.parametrize(("block", "yaml"), examples(), ids=lambda x: getattr(x, "title", ""))
def test_an_example_writes_the_yaml_shown_after_it(scratch: Path, block: Block, yaml: str) -> None:
    files = load(scratch, block)
    assert len(files) == 1
    assert emit_yaml(files[0].build().tree) == yaml


@pytest.mark.parametrize(
    "block",
    [b for b in blocks() if b.lang == "python"],
    ids=lambda b: b.title or "untitled",
)
def test_every_python_block_compiles(block: Block) -> None:
    compile(block.body, block.title or "<guide>", "exec")
