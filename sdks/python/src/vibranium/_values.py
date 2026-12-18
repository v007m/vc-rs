"""Template values (`${…}`), references, CEL and file values, and the fake data generators."""

from __future__ import annotations

import math
import re
from collections.abc import Callable
from typing import Literal as TypingLiteral
from typing import TypeAlias

from vibranium._node import BuildContext, Plain

Literal: TypeAlias = str | int | float | bool


def format_literal(value: Literal) -> str:
    """A pipe or generator argument as the template language writes it."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int | float):
        if isinstance(value, float) and not math.isfinite(value):
            raise TypeError(f"{value} is not a literal argument")
        from vibranium._numbers import js_number  # noqa: PLC0415

        return js_number(value)
    if "'" in value:
        raise TypeError(f"a text argument cannot hold ' (no escapes): {value}")
    return f"'{value}'"


def _call(name: str, args: tuple[Literal, ...]) -> str:
    if not args:
        return name
    return f"{name}({', '.join(format_literal(arg) for arg in args)})"


class Template:
    """A `${…}` value; str() gives the text, so it works inside f-strings."""

    __slots__ = ("_expr",)

    def __init__(self, expr: str) -> None:
        self._expr = expr

    @property
    def expression(self) -> str:
        return self._expr

    def pipe(self, name: str, *args: Literal) -> Template:
        """Add a pipe: `v("name").pipe("upper")` is `${var.name | upper}`."""
        return Template(f"{self._expr} | {_call(name, args)}")

    def __str__(self) -> str:
        return "${" + self._expr + "}"

    def __repr__(self) -> str:
        return f"Template({self._expr!r})"

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Template) and other._expr == self._expr

    def __hash__(self) -> int:
        return hash(self._expr)

    def __vc_build__(self, ctx: BuildContext) -> Plain:
        return str(self)


_IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def path_key(base: str, key: str | int) -> str:
    """Add one key to a template path, bracketing keys that are not identifiers."""
    if isinstance(key, int):
        return f"{base}[{key}]"
    if _IDENT.fullmatch(key):
        return f"{base}.{key}" if base else key
    if '"' in key:
        raise TypeError(f'a key cannot hold " (no escapes): {key}')
    return f'{base}["{key}"]'


def _ref(root: str, path: str | None = None) -> Template:
    return Template(f"{root}.{path}" if path else root)


def v(name: str) -> Template:
    """`${var.<name>}`."""
    return _ref("var", name)


def env(name: str) -> Template:
    """`${env.<name>}`."""
    return _ref("env", name)


def secret(name: str) -> Template:
    """`${secret.<name>}`."""
    return _ref("secret", name)


def example(column: str | None = None) -> Template:
    """`${example.<column>}`, or the whole row."""
    return _ref("example", column)


def item(path: str | None = None) -> Template:
    """`${item.<path>}` inside a forEach."""
    return _ref("item", path)


def iteration(key: TypingLiteral["index", "count"]) -> Template:
    """`${iteration.index}` or `${iteration.count}`."""
    return _ref("iteration", key)


def tool(path: str) -> Template:
    """`${tool.<path>}` inside a `tools` entry: `name`, `id`, `args.<name>`, `turn`, `index`, `calls`."""
    return _ref("tool", path)


def step(step_id: str, path: str | None = None) -> Template:
    """`${step.<id>.<path>}`."""
    return _ref(f"step.{step_id}", path)


def response(path: str) -> Template:
    """`${response.<path>}`."""
    return _ref("response", path)


def request(path: str) -> Template:
    """`${request.<path>}`."""
    return _ref("request", path)


def run(key: TypingLiteral["id", "startedAt", "profiles"]) -> Template:
    """`${run.<key>}`."""
    return _ref("run", key)


def generator(generator_id: str) -> Template:
    """`${generator.<id>}`."""
    return _ref("generator", generator_id)


def dataset(dataset_id: str) -> Template:
    """`${dataset.<id>}`."""
    return _ref("dataset", dataset_id)


def expr(cel: str) -> Plain:
    """A CEL value: `{$cel: …}`."""
    return {"$cel": cel}


def file(path: str) -> Plain:
    """A file's content: `{$file: …}`."""
    return {"$file": path}


def _gen(name: str) -> Callable[..., Template]:
    def make(*args: Literal | None) -> Template:
        kept = tuple(arg for arg in args if arg is not None)
        return Template(f"fake.{_call(name, kept)}")

    make.__name__ = name.rsplit(".", 1)[-1]
    make.__doc__ = f"`${{fake.{name}}}`."
    return make


class _Group:
    def __init__(self, prefix: str, names: dict[str, str]) -> None:
        for attr, name in names.items():
            setattr(self, attr, _gen(f"{prefix}.{name}"))


class _Fake:
    """The fake data generators, named as in the template language, in snake_case."""

    def __init__(self) -> None:
        groups = {
            "person": {"full_name": "fullName", "first_name": "firstName", "job_title": "jobTitle"},
            "internet": {"email": "email", "username": "username"},
            "phone": {"number": "number"},
            "location": {
                "street_address": "streetAddress",
                "city": "city",
                "zip_code": "zipCode",
                "country": "country",
                "country_code": "countryCode",
            },
            "string": {
                "uuid": "uuid",
                "alphanumeric": "alphanumeric",
                "from_reg_exp": "fromRegExp",
            },
            "lorem": {
                "word": "word",
                "words": "words",
                "sentence": "sentence",
                "paragraphs": "paragraphs",
            },
            "number": {"int": "int", "float": "float"},
            "commerce": {"price": "price"},
            "date": {"past": "past", "future": "future", "recent": "recent"},
            "helpers": {"array_element": "arrayElement"},
        }
        for group, names in groups.items():
            setattr(self, group, _Group(group, names))
        self.email = _gen("internet.email")

    def __getattr__(self, name: str) -> _Group:
        raise AttributeError(f"fake has no generator group {name}")


fake: _Fake = _Fake()
