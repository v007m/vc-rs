"""Builders that start from a definition file as written."""

from __future__ import annotations

import re
from pathlib import Path
from typing import Literal, overload

from vibranium._files import ApiFileBuilder, TestFileBuilder
from vibranium._node import Field
from vibranium._site import capture_site
from vibranium._yamlload import load_yaml

_KIND = re.compile(r"\.(test|api)\.ya?ml$")


@overload
def from_yaml(path: str | Path, kind: Literal["test"]) -> TestFileBuilder: ...
@overload
def from_yaml(path: str | Path, kind: Literal["api"]) -> ApiFileBuilder: ...
@overload
def from_yaml(path: str | Path, kind: None = None) -> TestFileBuilder | ApiFileBuilder: ...


def from_yaml(
    path: str | Path, kind: Literal["test", "api"] | None = None
) -> TestFileBuilder | ApiFileBuilder:
    """A file builder that starts from a `.test.yaml` or `.api.yaml` file; later calls add to it or replace its keys."""
    match = _KIND.search(str(path))
    if match is None:
        raise ValueError(
            f"{path} is not a definition file: its name must end in .test.yaml or .api.yaml"
        )
    found = match.group(1)
    if kind is not None and kind != found:
        raise ValueError(f"{path} is a {found} file, not a {kind} file")
    tree = load_yaml(Path(path).read_text(encoding="utf-8"))
    if not isinstance(tree, dict):
        raise ValueError(f"{path} does not hold a map of keys")
    site = capture_site()
    fields = [Field(key, value, site) for key, value in tree.items()]
    if found == "test":
        return TestFileBuilder(fields, site)
    return ApiFileBuilder(fields, site)
